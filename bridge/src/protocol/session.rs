//! Host endpoint of LBA-Link v1 (spec §8.4–8.6): WSEQ, reassembly, SEQ/ACK
//! (Go-back-N), credit, STATUS/NAK/PING/PONG/SYNC, HELLO handling.
//!
//! Sans-IO: `on_rom_words` takes words the ROM sent, `take_host_words` hands out
//! words for the ROM. Host time is counted in ticks (ROM STATUS words received,
//! §8.5.6); wall time (`now_ms`) is only used for the 2 s LINK_LOST rule.
//!
//! M3 robustness additions (documented in docs/m3/protocol.md):
//! - a STATUS is applied only when the last two STATUS words received are identical
//!   (LINK words have no CRC; a bit flip in `ack` would otherwise lose a packet),
//!   and every STATUS change is sent twice;
//! - strict word structure in the reassembler (`packet::Reassembler`);
//! - NAK holdoff: the same `expect` is NAKed at most once per 8 ticks, and a NAK
//!   for the same `expect` within 8 ticks of a rewind is ignored.
use std::collections::VecDeque;

use super::consts::*;
use super::msg::{Hello, HelloAck};
use super::packet::{bytes_to_words, encode_bytes, seq_dist, seq_next, Packet, Reasm, Reassembler};
use super::word::{self, link_word, stamp, status_word, RxWord, WseqRx};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LinkEvent {
    /// HELLO accepted. `resumed` = same epoch as the previous session.
    SessionStarted { epoch: u16, host_session: u32, resumed: bool, hello: Hello },
    /// 2 s of wall time without any ROM word while running (§8.5.6).
    LinkLost,
    /// Words seen again after LinkLost.
    LinkBack,
}

#[derive(Debug, Default, Clone, Copy)]
pub struct HostStats {
    pub rom_words: u64,
    pub host_words: u64,
    pub null_rx: u64,
    pub invalid_rx: u64,
    pub nodev_rx: u64,
    pub dup_rx: u64,
    pub gap_rx: u64,
    pub pkts_rx: u64,
    pub pkts_dup: u64,
    pub pkts_ooo: u64,
    pub crc_err: u64,
    pub len_err: u64,
    pub magic_err: u64,
    pub naks_tx: u64,
    pub naks_rx: u64,
    pub rewinds: u64,
    pub rto: u64,
    pub pkts_tx: u64,
    pub pkts_retx: u64,
    pub status_rx: u64,
    pub status_applied: u64,
    pub status_rejected: u64,
    pub sync_rx: u64,
    pub pings: u64,
    pub hellos: u64,
    pub sessions: u64,
    pub resumed: u64,
    pub link_lost: u64,
    pub abandoned: u64,
    pub credit_stalls: u64,
    pub credit_syncs_tx: u64,
    pub credit_syncs_rx: u64,
    pub ack_restored: u64,
}

impl HostStats {
    pub fn fields(&self) -> Vec<(&'static str, u64)> {
        vec![
            ("romWords", self.rom_words),
            ("hostWords", self.host_words),
            ("nullRx", self.null_rx),
            ("invalidRx", self.invalid_rx),
            ("nodevRx", self.nodev_rx),
            ("dupRx", self.dup_rx),
            ("gapRx", self.gap_rx),
            ("pktsRx", self.pkts_rx),
            ("pktsDup", self.pkts_dup),
            ("pktsOoo", self.pkts_ooo),
            ("crcErr", self.crc_err),
            ("lenErr", self.len_err),
            ("magicErr", self.magic_err),
            ("naksTx", self.naks_tx),
            ("naksRx", self.naks_rx),
            ("rewinds", self.rewinds),
            ("rto", self.rto),
            ("pktsTx", self.pkts_tx),
            ("pktsRetx", self.pkts_retx),
            ("statusRx", self.status_rx),
            ("statusApplied", self.status_applied),
            ("statusRejected", self.status_rejected),
            ("syncRx", self.sync_rx),
            ("pings", self.pings),
            ("hellos", self.hellos),
            ("sessions", self.sessions),
            ("resumed", self.resumed),
            ("linkLost", self.link_lost),
            ("abandoned", self.abandoned),
            ("creditStalls", self.credit_stalls),
            ("creditSyncsTx", self.credit_syncs_tx),
            ("creditSyncsRx", self.credit_syncs_rx),
            ("ackRestored", self.ack_restored),
        ]
    }
}

struct TxPkt {
    seq: u8,
    words: Vec<u32>,
    sent: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HostSession {
    None,
    Active { epoch: u16, host_session: u32 },
}

pub struct HostLink {
    // word layer
    wseq_rx: WseqRx,
    tx_wseq: u8,
    // RX packet layer (ROM -> host)
    reasm: Reassembler,
    expect: u8,
    ack: u8,
    rx_data_total: u16,
    nak_last: Option<(u8, u32)>,
    // TX packet layer (host -> ROM)
    next_seq: u8,
    unacked: VecDeque<TxPkt>,
    /// acked packets kept for an ack-regression restore (M3 rule 10), newest last
    acked_hist: VecDeque<TxPkt>,
    send_idx: usize,
    app_q: VecDeque<(u8, Vec<u8>)>,
    urgent: VecDeque<Vec<u32>>, // unsequenced packets (HELLO_ACK), sent before anything else
    cur: VecDeque<u32>,         // words of the packet being emitted
    cur_is_seq: bool,
    data_sent_total: u16,
    peer_limit: Option<u16>,
    last_status: Option<u32>,
    peer_ack: u8,
    last_progress_tick: u32,
    last_rewind: Option<(u8, u32)>,
    prev_credit: Option<u32>,
    last_credit_tick: Option<u32>,
    // link words
    link_out: VecDeque<u32>,
    status_pending: u8,
    last_status_sent: Option<(u8, u16)>,
    last_sync_nonce: Option<(u16, u32)>,
    // session
    pub session: HostSession,
    last_epoch: Option<u16>,
    session_counter: u32,
    pub host_flags: u8,
    pub bridge_flags: u8,
    pub model_short: String,
    // time
    pub ticks: u32,
    last_word_ms: Option<u64>,
    lost: bool,
    // outputs
    inbox: VecDeque<Packet>,
    events: VecDeque<LinkEvent>,
    pub stats: HostStats,
}

impl Default for HostLink {
    fn default() -> Self {
        Self::new()
    }
}

impl HostLink {
    pub fn new() -> Self {
        Self {
            wseq_rx: WseqRx::default(),
            tx_wseq: 0,
            reasm: Reassembler::new(HOST_MAX_RX_PAYLOAD),
            expect: 1,
            ack: 0,
            rx_data_total: 0,
            nak_last: None,
            next_seq: 1,
            unacked: VecDeque::new(),
            acked_hist: VecDeque::new(),
            send_idx: 0,
            app_q: VecDeque::new(),
            urgent: VecDeque::new(),
            cur: VecDeque::new(),
            cur_is_seq: false,
            data_sent_total: 0,
            peer_limit: None,
            last_status: None,
            peer_ack: 0,
            last_progress_tick: 0,
            last_rewind: None,
            prev_credit: None,
            last_credit_tick: None,
            link_out: VecDeque::new(),
            status_pending: 0,
            last_status_sent: None,
            last_sync_nonce: None,
            session: HostSession::None,
            last_epoch: None,
            session_counter: 0x9A01_F2C4,
            host_flags: 0x01,
            bridge_flags: 0x40 | 0x10, // transport=emulator, fastclk_ok
            model_short: String::from("mock"),
            ticks: 0,
            last_word_ms: None,
            lost: false,
            inbox: VecDeque::new(),
            events: VecDeque::new(),
            stats: HostStats::default(),
        }
    }

    // ------------------------------------------------------------------ app API
    /// Queues an app packet for the ROM (sequenced). Returns false if the session is down.
    pub fn send(&mut self, ty: u8, payload: Vec<u8>) {
        self.app_q.push_back((ty, payload));
    }
    pub fn recv(&mut self) -> Option<Packet> {
        self.inbox.pop_front()
    }
    pub fn poll_event(&mut self) -> Option<LinkEvent> {
        self.events.pop_front()
    }
    pub fn in_session(&self) -> bool {
        matches!(self.session, HostSession::Active { .. })
    }
    /// Packets queued or unacknowledged.
    pub fn backlog(&self) -> usize {
        self.app_q.len() + self.unacked.len()
    }
    pub fn unacked(&self) -> usize {
        self.unacked.len()
    }
    pub fn lost(&self) -> bool {
        self.lost
    }

    // ------------------------------------------------------------------ RX
    pub fn on_rom_words(&mut self, words: &[u32], now_ms: u64) {
        if !words.is_empty() {
            self.last_word_ms = Some(now_ms);
            if self.lost {
                self.lost = false;
                self.events.push_back(LinkEvent::LinkBack);
            }
        }
        for &w in words {
            self.stats.rom_words += 1;
            self.rx_word(w);
        }
    }

    /// Wall-clock check (§8.5.6). Call regularly while the emulator runs (not paused).
    pub fn check_wall(&mut self, now_ms: u64) {
        if let Some(t) = self.last_word_ms {
            if !self.lost && now_ms.saturating_sub(t) >= HOST_LOST_MS {
                self.lost = true;
                self.stats.link_lost += 1;
                self.events.push_back(LinkEvent::LinkLost);
            }
        }
    }

    fn rx_word(&mut self, w: u32) {
        match self.wseq_rx.classify(w) {
            RxWord::Null => self.stats.null_rx += 1,
            RxWord::Invalid { nodev } => {
                if nodev {
                    self.stats.nodev_rx += 1;
                } else {
                    self.stats.invalid_rx += 1;
                }
                if self.reasm.abort() {
                    self.nak(NAK_WSEQ_GAP);
                }
            }
            RxWord::Duplicate => self.stats.dup_rx += 1,
            RxWord::Data { w, gap } => {
                self.prev_credit = None;
                if gap {
                    self.stats.gap_rx += 1;
                    if self.reasm.abort() {
                        self.nak(NAK_WSEQ_GAP);
                    }
                }
                self.rx_data_total = self.rx_data_total.wrapping_add(1);
                match self.reasm.feed(w) {
                    Reasm::None => {}
                    Reasm::Packet(p) => self.rx_packet(p),
                    Reasm::Error(r) => {
                        match r {
                            NAK_CRC => self.stats.crc_err += 1,
                            NAK_MAGIC => self.stats.magic_err += 1,
                            _ => self.stats.len_err += 1,
                        }
                        self.nak(r);
                    }
                }
            }
            RxWord::Link { w, gap } => {
                if gap {
                    self.stats.gap_rx += 1;
                    if self.reasm.abort() {
                        self.nak(NAK_WSEQ_GAP);
                    }
                }
                self.rx_link(w);
            }
        }
    }

    fn nak(&mut self, reason: u8) {
        if let Some((e, t)) = self.nak_last {
            if e == self.expect && self.ticks.wrapping_sub(t) < HOST_NAK_HOLDOFF_TICKS {
                return;
            }
        }
        self.nak_last = Some((self.expect, self.ticks));
        self.stats.naks_tx += 1;
        self.link_out.push_back(link_word(LT_NAK, self.expect, reason, 0));
    }

    fn rx_link(&mut self, w: u32) {
        let h = word::header(w);
        let (a, b, c) = (word::p0(w), word::p1(w), word::p2(w));
        if h & 7 != LT_CREDIT {
            self.prev_credit = None;
        }
        match h & 7 {
            LT_CREDIT => {
                let body = w & 0x00FF_FFFF;
                if self.prev_credit == Some(body) {
                    self.prev_credit = None;
                    self.stats.credit_syncs_rx += 1;
                    let lost = u16::from_le_bytes([a, b]).wrapping_sub(self.rx_data_total);
                    if lost <= 1024 {
                        self.rx_data_total = self.rx_data_total.wrapping_add(lost);
                        self.status_pending = 2;
                    }
                } else {
                    self.prev_credit = Some(body);
                }
            }
            LT_STATUS => {
                self.stats.status_rx += 1;
                self.ticks = self.ticks.wrapping_add(1);
                self.status_pending = self.status_pending.max(1);
                let body = w & 0x00FF_FFFF;
                let confirmed = self.last_status == Some(body);
                self.last_status = Some(body);
                if confirmed {
                    self.apply_status(a, u16::from_le_bytes([b, c]));
                }
                self.check_rto();
            }
            LT_NAK => {
                self.stats.naks_rx += 1;
                if let Some((e, t)) = self.last_rewind {
                    if e == a && self.ticks.wrapping_sub(t) < HOST_NAK_HOLDOFF_TICKS {
                        return;
                    }
                }
                self.rewind(a);
            }
            LT_PING => {
                self.stats.pings += 1;
                self.link_out.push_back(link_word(LT_PONG, a, b, self.host_flags));
            }
            LT_SYNC => {
                self.stats.sync_rx += 1;
                // Outside a session (fresh host, or a ROM still in an old session after the
                // host restarted) SYNC is not answered: the ROM's RESYNC then fails, goes
                // LINK_LOST -> NO_DEVICE and re-HELLOs. Answering it let the ROM "recover"
                // into a session the host does not have, and it never re-HELLOed.
                if c == 0 && self.in_session() {
                    let nonce = u16::from_le_bytes([a, b]);
                    let fresh = match self.last_sync_nonce {
                        Some((n, t)) => n != nonce || self.ticks.wrapping_sub(t) > 10,
                        None => true,
                    };
                    if fresh {
                        self.last_sync_nonce = Some((nonce, self.ticks));
                        self.reasm.abort();
                        self.rewind(0);
                        self.link_out.push_back(link_word(LT_SYNC, a, b, 1));
                        self.status_pending = 2;
                    }
                }
            }
            _ => {} // PONG (H->R only) and reserved types ignored
        }
    }

    fn apply_status(&mut self, ack: u8, limit: u16) {
        // ack: in [last confirmed ack, highest seq sent] (serial compare)
        let hi = self.unacked.iter().rev().find(|p| p.sent).map(|p| p.seq).unwrap_or(self.peer_ack);
        let ok_ack = ack == self.peer_ack || self.peer_ack_le(ack, hi);
        // limit: never decreases; at most sent + window
        let ok_lim = match self.peer_limit {
            None => true,
            Some(old) => {
                let up = limit.wrapping_sub(old) as i16;
                let ahead = limit.wrapping_sub(self.data_sent_total) as i16;
                up >= 0 && ahead <= ROM_RX_WINDOW as i16
            }
        };
        if !ok_ack && self.peer_limit.is_none() && self.unacked.is_empty() {
            // First STATUS after HELLO, nothing of this session sent yet: an ack we cannot
            // place belongs to the previous session (a ROM in HELLO_WAIT after unplug still
            // reports its old ack). Take the credit only. Rejecting it left the host with no
            // credit for HELLO_ACK and the ROM re-HELLOed forever (T7 unplug).
            self.stats.status_applied += 1;
            self.data_sent_total = limit.wrapping_sub(ROM_RX_WINDOW);
            self.peer_limit = Some(limit);
            return;
        }
        if !ok_ack && ok_lim && ack != self.peer_ack && self.restore_acked(ack) {
            return;
        }
        if !(ok_ack && ok_lim) {
            if std::env::var_os("LBA_DEBUG_STATUS").is_some() && self.stats.status_rejected < 5 {
                eprintln!("reject STATUS ack {ack} limit {limit}: ok_ack {ok_ack} ok_lim {ok_lim} peer_ack {} hi {hi} peer_limit {:?} sent {} unacked {:?}",
                    self.peer_ack, self.peer_limit, self.data_sent_total, self.unacked.iter().map(|p| (p.seq, p.sent)).collect::<Vec<_>>());
            }
            self.stats.status_rejected += 1;
            return;
        }
        self.stats.status_applied += 1;
        if self.peer_limit.is_none() {
            // First STATUS of this host process / session: align our counter so the
            // credit equals the ROM window (nothing of ours is in flight yet).
            self.data_sent_total = limit.wrapping_sub(ROM_RX_WINDOW);
        }
        self.peer_limit = Some(limit);
        if ack != self.peer_ack {
            if std::env::var_os("LBA_DEBUG_STATUS").is_some() {
                eprintln!("tick {} apply ack {} -> {ack} limit {limit} last_status {:06x?}", self.ticks, self.peer_ack, self.last_status);
            }
            self.peer_ack = ack;
            self.last_progress_tick = self.ticks;
            // drop acked packets
            while let Some(p) = self.unacked.front() {
                if !p.sent {
                    break;
                }
                let s = p.seq;
                let p = self.unacked.pop_front().unwrap();
                self.acked_hist.push_back(p);
                if self.acked_hist.len() > MAX_UNACKED {
                    self.acked_hist.pop_front();
                }
                self.send_idx = self.send_idx.saturating_sub(1);
                if s == ack {
                    break;
                }
            }
        }
    }

    /// A confirmed STATUS whose ack is behind ours: an earlier ack was corrupted the same
    /// way twice. Put the packets after `ack` back from the history and resend them.
    fn restore_acked(&mut self, ack: u8) -> bool {
        let Some(pos) = self.acked_hist.iter().position(|p| p.seq == seq_next(ack)) else {
            return false;
        };
        let back: Vec<TxPkt> = self.acked_hist.drain(pos..).collect();
        if back.len() + self.unacked.len() > MAX_UNACKED || back.last().map(|p| p.seq) != Some(self.peer_ack) {
            return false;
        }
        for p in back.into_iter().rev() {
            self.unacked.push_front(p);
        }
        self.stats.ack_restored += 1;
        self.peer_ack = ack;
        self.send_idx = 0;
        self.cur.clear();
        self.last_progress_tick = self.ticks;
        true
    }

    /// true if `ack` lies within (peer_ack, hi] in the SEQ ring.
    fn peer_ack_le(&self, ack: u8, hi: u8) -> bool {
        let d_ack = seq_dist(self.peer_ack.max(1), ack);
        let d_hi = seq_dist(self.peer_ack.max(1), hi);
        if self.peer_ack == 0 {
            // nothing acked yet in this session: valid acks are 1..=hi
            return ack >= 1 && seq_dist(1, ack) <= seq_dist(1, hi);
        }
        d_ack >= 1 && d_ack <= d_hi
    }

    fn check_rto(&mut self) {
        let outstanding = self.unacked.front().map(|p| p.sent).unwrap_or(false);
        if !outstanding {
            self.last_progress_tick = self.ticks;
            return;
        }
        if self.ticks.wrapping_sub(self.last_progress_tick) >= HOST_RTO_TICKS {
            self.stats.rto += 1;
            self.last_progress_tick = self.ticks;
            self.rewind(0);
        }
    }

    /// Go-back-N from the first unacknowledged packet.
    fn rewind(&mut self, expect: u8) {
        if self.unacked.is_empty() {
            return;
        }
        self.stats.rewinds += 1;
        self.last_rewind = Some((expect, self.ticks));
        self.send_idx = 0;
        if self.cur_is_seq {
            self.cur.clear(); // abort the packet being sent; the next SOP drops the partial
        }
    }

    fn rx_packet(&mut self, p: Packet) {
        if p.seq == 0 {
            if p.ty == T_HELLO {
                self.on_hello(&p.payload);
            }
            return; // other unsequenced packets are not valid R->H
        }
        if !self.in_session() {
            return; // no ack outside a session; the ROM re-sends HELLO
        }
        if p.seq == self.expect {
            self.stats.pkts_rx += 1;
            self.ack = p.seq;
            self.expect = seq_next(p.seq);
            self.status_pending = 2;
            self.inbox.push_back(p);
        } else if seq_dist(p.seq, self.ack) < DUP_RANGE && self.ack != 0 {
            self.stats.pkts_dup += 1;
            self.status_pending = 2;
        } else {
            self.stats.pkts_ooo += 1;
            self.nak(NAK_ORDER);
        }
    }

    fn on_hello(&mut self, payload: &[u8]) {
        self.stats.hellos += 1;
        let Some(h) = Hello::decode(payload) else { return };
        let ok = h.proto_major == PROTO_MAJOR;
        let resumed = self.last_epoch == Some(h.epoch);
        let host_session = match self.session {
            HostSession::Active { epoch, host_session } if epoch == h.epoch => host_session,
            _ if resumed && h.resume_session != 0 => h.resume_session,
            _ => {
                self.session_counter = self.session_counter.wrapping_mul(1_103_515_245).wrapping_add(12345);
                self.session_counter | 1
            }
        };
        let already = matches!(self.session, HostSession::Active { epoch, .. } if epoch == h.epoch);
        // reset link SEQ state (§8.6.2)
        self.expect = 1;
        self.ack = 0;
        self.nak_last = None;
        self.next_seq = 1;
        self.stats.abandoned += self.unacked.len() as u64;
        self.unacked.clear();
        self.acked_hist.clear();
        self.send_idx = 0;
        self.cur.clear();
        self.urgent.clear();
        self.peer_ack = 0;
        self.last_status = None;
        self.peer_limit = None;
        let ack = HelloAck {
            proto_ok: ok as u8,
            proto_minor: PROTO_MINOR.min(h.proto_minor),
            epoch_echo: h.epoch,
            host_session,
            resume_result: if resumed { 1 } else { 0 },
            bridge_flags: self.bridge_flags,
            max_rx_payload: HOST_MAX_RX_PAYLOAD as u16,
            host_window_words: HOST_RX_WINDOW,
            bridge_name: "LLM Boy Advance 0.1.0".into(),
            model_short: self.model_short.clone(),
        };
        let mut words = Vec::new();
        bytes_to_words(&encode_bytes(T_HELLO_ACK, 0, &ack.encode()), &mut words);
        self.urgent.push_back(words);
        self.status_pending = 2;
        if !ok {
            return;
        }
        self.session = HostSession::Active { epoch: h.epoch, host_session };
        self.last_epoch = Some(h.epoch);
        if !already {
            self.stats.sessions += 1;
            if resumed {
                self.stats.resumed += 1;
            }
        }
        self.events.push_back(LinkEvent::SessionStarted { epoch: h.epoch, host_session, resumed, hello: h });
    }

    // ------------------------------------------------------------------ TX
    fn has_words(&self) -> bool {
        !self.link_out.is_empty() || self.status_pending > 0 || !self.cur.is_empty() || !self.urgent.is_empty() || self.can_start_packet()
    }

    fn credit(&self) -> i32 {
        match self.peer_limit {
            Some(l) => l.wrapping_sub(self.data_sent_total) as i16 as i32,
            None => 0,
        }
    }

    fn next_packet_words(&self) -> Option<usize> {
        if !self.urgent.is_empty() {
            return self.urgent.front().map(|w| w.len());
        }
        if !self.in_session() {
            return None;
        }
        if let Some(p) = self.unacked.get(self.send_idx) {
            return Some(p.words.len());
        }
        if self.unacked.len() >= MAX_UNACKED {
            return None;
        }
        self.app_q.front().map(|(_, p)| super::packet::words_for_len(p.len()))
    }

    fn can_start_packet(&self) -> bool {
        match self.next_packet_words() {
            Some(n) => self.credit() >= n as i32,
            None => false,
        }
    }

    fn start_packet(&mut self) -> bool {
        let Some(n) = self.next_packet_words() else { return false };
        if self.credit() < n as i32 {
            self.stats.credit_stalls += 1;
            // Credit too low: our count may include words the ROM never received (lost in
            // transit). Send our DATA-word count twice back to back (CREDIT sync, M3).
            let due = self.last_credit_tick.map(|t| self.ticks.wrapping_sub(t) >= 4).unwrap_or(true);
            if due && self.peer_limit.is_some() && self.cur.is_empty() {
                self.last_credit_tick = Some(self.ticks);
                self.stats.credit_syncs_tx += 1;
                let n = self.data_sent_total;
                for _ in 0..2 {
                    self.link_out.push_back(link_word(LT_CREDIT, n as u8, (n >> 8) as u8, 0));
                }
            }
            return false;
        }
        if let Some(w) = self.urgent.pop_front() {
            self.cur.extend(w);
            self.cur_is_seq = false;
            return true;
        }
        if self.send_idx >= self.unacked.len() {
            let (ty, payload) = self.app_q.pop_front().unwrap();
            let seq = self.next_seq;
            self.next_seq = seq_next(seq);
            let mut words = Vec::new();
            bytes_to_words(&encode_bytes(ty, seq, &payload), &mut words);
            self.unacked.push_back(TxPkt { seq, words, sent: false });
        }
        let p = &mut self.unacked[self.send_idx];
        if p.sent {
            self.stats.pkts_retx += 1;
        } else {
            self.stats.pkts_tx += 1;
        }
        p.sent = true;
        self.cur.extend(p.words.iter().copied());
        self.cur_is_seq = true;
        self.send_idx += 1;
        if self.unacked.front().map(|p| p.sent).unwrap_or(false) && self.send_idx == 1 {
            // first outstanding packet: start the RTO clock
            self.last_progress_tick = self.ticks;
        }
        true
    }

    fn next_word(&mut self) -> Option<u32> {
        if let Some(w) = self.link_out.pop_front() {
            return Some(w);
        }
        if self.status_pending > 0 {
            self.status_pending -= 1;
            let limit = self.rx_data_total.wrapping_add(HOST_RX_WINDOW);
            if self.last_status_sent != Some((self.ack, limit)) {
                // changed: send it twice so the ROM can confirm it immediately
                self.last_status_sent = Some((self.ack, limit));
                self.status_pending = 1;
            }
            return Some(status_word(self.ack, limit));
        }
        if self.cur.is_empty() && !self.start_packet() {
            return None;
        }
        let w = self.cur.pop_front()?;
        self.data_sent_total = self.data_sent_total.wrapping_add(1);
        Some(w)
    }

    /// Up to `room` words for the ROM, stamped with WSEQ and MORE.
    pub fn take_host_words(&mut self, room: usize, out: &mut Vec<u32>) {
        let start = out.len();
        while out.len() - start < room {
            match self.next_word() {
                Some(w) => out.push(w),
                None => break,
            }
        }
        let n = out.len() - start;
        let more_after = self.has_words();
        for i in 0..n {
            let more = i + 1 < n || more_after;
            self.tx_wseq = (self.tx_wseq + 1) & 3;
            out[start + i] = stamp(out[start + i], self.tx_wseq, more);
        }
        self.stats.host_words += n as u64;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::msg::Hello;

    /// Builds the ROM side of a HELLO as DATA words.
    fn rom_hello_words(epoch: u16, wseq0: &mut u8) -> Vec<u32> {
        let h = Hello { proto_major: 1, epoch, max_rx_payload: 1024, rx_window_words: 512, rom_name: "t".into(), ..Default::default() };
        let mut w = vec![];
        bytes_to_words(&encode_bytes(T_HELLO, 0, &h.encode()), &mut w);
        w.into_iter()
            .map(|x| {
                *wseq0 = (*wseq0 + 1) & 3;
                stamp(x, *wseq0, true)
            })
            .collect()
    }

    #[test]
    fn hello_gets_ack_after_status() {
        let mut l = HostLink::new();
        let mut ws = 0u8;
        let mut words = rom_hello_words(0x3C71, &mut ws);
        for _ in 0..2 {
            ws = (ws + 1) & 3;
            words.push(stamp(status_word(0, 512), ws, false));
        }
        l.on_rom_words(&words, 0);
        assert!(matches!(l.poll_event(), Some(LinkEvent::SessionStarted { epoch: 0x3C71, resumed: false, .. })));
        let mut out = vec![];
        l.take_host_words(128, &mut out);
        // STATUS x2 then HELLO_ACK words
        let mut r = Reassembler::new(1024);
        let mut got = None;
        for w in &out {
            if word::kind(word::header(*w)) == KIND_DATA {
                if let Reasm::Packet(p) = r.feed(*w) {
                    got = Some(p);
                }
            }
        }
        let p = got.expect("HELLO_ACK");
        assert_eq!((p.ty, p.seq), (T_HELLO_ACK, 0));
        let a = HelloAck::decode(&p.payload).unwrap();
        assert_eq!((a.proto_ok, a.epoch_echo, a.resume_result), (1, 0x3C71, 0));
    }
}
