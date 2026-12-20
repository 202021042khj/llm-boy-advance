//! Host-compiled ROM link layer (feature "romsim"): the real C code of
//! rom/src/link driven by rom/link-host/sim.c. One simulator per process; all
//! access goes through `RomSim`, which holds a global lock.
use std::sync::{Mutex, MutexGuard};

#[repr(C)]
#[derive(Debug, Default, Clone, Copy)]
pub struct LinkStats {
    pub state: u32,
    pub epoch: u32,
    pub host_session: u32,
    pub frame: u32,
    pub words_total: u32,
    pub null_rx: u32,
    pub inval_rx: u32,
    pub ff_total: u32,
    pub dup_rx: u32,
    pub gap_rx: u32,
    pub rx_overflow: u32,
    pub lq_overflow: u32,
    pub si_retry_total: u32,
    pub si_burst_end: u32,
    pub overlap: u32,
    pub probes_forced: u32,
    pub wd_resets: u32,
    pub pkts_rx: u32,
    pub pkts_dup: u32,
    pub pkts_ooo: u32,
    pub crc_err: u32,
    pub len_err: u32,
    pub magic_err: u32,
    pub naks_tx: u32,
    pub naks_rx: u32,
    pub rewinds: u32,
    pub rto: u32,
    pub pkts_tx: u32,
    pub pkts_retx: u32,
    pub status_applied: u32,
    pub status_rejected: u32,
    pub resyncs: u32,
    pub resync_ok: u32,
    pub link_lost: u32,
    pub nodev_enter: u32,
    pub nodev_words: u32,
    pub hello_tx: u32,
    pub sessions: u32,
    pub state_changes: u32,
    pub isr_count: u32,
    pub isr_cycles_total: u32,
    pub isr_cycles_max: u32,
    pub pings_tx: u32,
    pub pongs_rx: u32,
    pub oq_count: u32,
    pub oq_sent: u32,
    pub oq_accepted: u32,
    pub last_msg_id: u32,
    pub ack_restored: u32,
}

#[repr(C)]
#[derive(Debug, Default, Clone, Copy)]
pub struct SimHwStats {
    pub frames: u32,
    pub words: u32,
    pub starts: u32,
    pub start_overlap: u32,
    pub start_si_high: u32,
    pub rx_underrun: u32,
    pub tx_dropped: u32,
    pub ext_stalls: u32,
    pub spi_inits: u32,
    pub isr_cycles: u32,
    pub inbox_overflow: u32,
    pub unacked: u32,
}

pub const ST_DISABLED: u32 = 0;
pub const ST_NO_DEVICE: u32 = 1;
pub const ST_HELLO_WAIT: u32 = 2;
pub const ST_SESSION: u32 = 3;
pub const ST_RESYNC: u32 = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(i32)]
pub enum SiProfile {
    None = 0,
    Rp2040 = 1,
    SlowSlave = 2,
    StuckHigh = 7,
}

extern "C" {
    fn sim_reset(seed: u32, keep_sram: i32);
    fn sim_set_attached(a: i32);
    fn sim_set_extclock(e: i32);
    fn sim_set_main_stall(frames: i32);
    fn sim_set_si_profile(p: i32, arg: u32);
    fn sim_push_rx(w: *const u32, n: i32) -> i32;
    fn sim_rx_depth() -> i32;
    fn sim_run_frame(out: *mut u32, cap: i32) -> i32;
    fn sim_send(ty: u8, p: *const u8, len: u16) -> i32;
    fn sim_can_send() -> i32;
    fn sim_chat_send(p: *const u8, len: u32) -> i32;
    fn sim_set_waiting(w: i32);
    fn sim_recv(ty: *mut u8, p: *mut u8, cap: i32) -> i32;
    fn sim_stats(ls: *mut LinkStats, hw: *mut SimHwStats);
}

static LOCK: Mutex<()> = Mutex::new(());

/// Exclusive handle to the process-wide ROM simulator.
pub struct RomSim {
    _g: MutexGuard<'static, ()>,
}

impl RomSim {
    /// Locks and resets the simulator (fresh boot, empty SRAM).
    pub fn new(seed: u32) -> Self {
        let g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        unsafe { sim_reset(seed, 0) };
        Self { _g: g }
    }
    /// Reboot keeping SRAM (new epoch).
    pub fn reboot(&mut self, seed: u32) {
        unsafe { sim_reset(seed, 1) };
    }
    pub fn set_attached(&mut self, a: bool) {
        unsafe { sim_set_attached(a as i32) }
    }
    pub fn set_extclock(&mut self, e: bool) {
        unsafe { sim_set_extclock(e as i32) }
    }
    /// Skip the ROM main loop (link_update) for `frames` frames; ISRs keep running.
    pub fn stall_main(&mut self, frames: u32) {
        unsafe { sim_set_main_stall(frames as i32) }
    }
    pub fn set_si_profile(&mut self, p: SiProfile) {
        unsafe { sim_set_si_profile(p as i32, 0) }
    }
    /// Host -> ROM words (llm-sio RX ring). Returns how many fit.
    pub fn push_rx(&mut self, w: &[u32]) -> usize {
        unsafe { sim_push_rx(w.as_ptr(), w.len() as i32) as usize }
    }
    pub fn rx_depth(&self) -> usize {
        unsafe { sim_rx_depth() as usize }
    }
    /// Runs one frame; returns the words the ROM sent (only while attached).
    pub fn run_frame(&mut self) -> Vec<u32> {
        let mut buf = vec![0u32; 512];
        let n = unsafe { sim_run_frame(buf.as_mut_ptr(), buf.len() as i32) };
        buf.truncate(n as usize);
        buf
    }
    pub fn send(&mut self, ty: u8, p: &[u8]) -> bool {
        unsafe { sim_send(ty, p.as_ptr(), p.len() as u16) == 0 }
    }
    pub fn can_send(&self) -> bool {
        unsafe { sim_can_send() != 0 }
    }
    pub fn chat_send(&mut self, text: &[u8]) -> i32 {
        unsafe { sim_chat_send(text.as_ptr(), text.len() as u32) }
    }
    pub fn set_waiting(&mut self, w: bool) {
        unsafe { sim_set_waiting(w as i32) }
    }
    pub fn recv(&mut self) -> Option<(u8, Vec<u8>)> {
        let mut ty = 0u8;
        let mut b = vec![0u8; 1100];
        let n = unsafe { sim_recv(&mut ty, b.as_mut_ptr(), b.len() as i32) };
        if n < 0 {
            return None;
        }
        b.truncate(n as usize);
        Some((ty, b))
    }
    pub fn stats(&self) -> (LinkStats, SimHwStats) {
        let mut a = LinkStats::default();
        let mut b = SimHwStats::default();
        unsafe { sim_stats(&mut a, &mut b) };
        (a, b)
    }
}

// ======================================================================= harness
use crate::driver::LinkDriver;
use crate::transport::mock::MockTransport;

pub type Fault = Box<dyn FnMut(&mut Vec<u32>)>;

/// C ROM link layer <-> Rust HostLink + HostApp over a mock transport that models the
/// llm-sio RX lead depth (<= 128 words). Optional fault hooks on both directions.
pub struct Harness {
    pub sim: RomSim,
    pub drv: LinkDriver<MockTransport>,
    pub frame: u64,
    pub to_host: Option<Fault>,
    pub to_rom: Option<Fault>,
    pub host_stalled: bool,
    pub max_depth: usize,
}

impl Harness {
    pub fn new(seed: u32) -> Self {
        Self { sim: RomSim::new(seed), drv: LinkDriver::new(MockTransport::default()), frame: 0, to_host: None, to_rom: None, host_stalled: false, max_depth: 128 }
    }
    pub fn now_ms(&self) -> u64 {
        self.frame * 16742 / 1000
    }
    pub fn step(&mut self) {
        let mut w = self.sim.run_frame();
        if let Some(f) = self.to_host.as_mut() {
            f(&mut w);
        }
        self.drv.transport.from_rom.extend(w);
        self.frame += 1;
        if self.host_stalled {
            return;
        }
        self.drv.transport.max_depth = self.max_depth.saturating_sub(self.sim.rx_depth());
        let now = self.now_ms();
        self.drv.step(now);
        let mut out: Vec<u32> = self.drv.transport.to_rom.drain(..).collect();
        if let Some(f) = self.to_rom.as_mut() {
            f(&mut out);
        }
        self.sim.push_rx(&out);
    }
    pub fn run(&mut self, frames: u32) {
        for _ in 0..frames {
            self.step();
        }
    }
    pub fn run_until(&mut self, max: u32, mut cond: impl FnMut(&mut Self) -> bool) -> Option<u32> {
        for i in 0..max {
            if cond(self) {
                return Some(i);
            }
            self.step();
        }
        if cond(self) { Some(max) } else { None }
    }
    pub fn ls(&self) -> LinkStats {
        self.sim.stats().0
    }
    pub fn hw(&self) -> SimHwStats {
        self.sim.stats().1
    }
    pub fn state(&self) -> u32 {
        self.ls().state
    }
}

// ======================================================================= faults (T5)
/// Byte source for fault/traffic decisions: fuzzer input (then zeros) or xorshift.
pub enum ByteSrc<'a> {
    Data(&'a [u8], usize),
    Rng(u32),
}
impl ByteSrc<'_> {
    pub fn next(&mut self) -> u8 {
        match self {
            ByteSrc::Data(d, i) => {
                let b = d.get(*i).copied().unwrap_or(0xFF); // exhausted: no more faults
                *i += 1;
                b
            }
            ByteSrc::Rng(s) => {
                *s ^= *s << 13;
                *s ^= *s >> 17;
                *s ^= *s << 5;
                (*s >> 11) as u8
            }
        }
    }
    pub fn exhausted(&self) -> bool {
        matches!(self, ByteSrc::Data(d, i) if *i >= d.len())
    }
}

#[derive(Debug, Default, Clone, Copy)]
pub struct FaultCounts {
    pub flips: u32,
    pub deletes: u32,
    pub dups: u32,
    pub ff_bursts: u32,
    pub words_seen: u64,
}

/// Fault model of spec T5 (bit flips, word deletion/duplication, 0xFFFFFFFF bursts),
/// with a minimum spacing between faults per direction (`spacing` words): within that
/// distance the protocol must detect every fault deterministically (single-bit flips
/// vs CRC-16, deletions of <= 3 words vs WSEQ, FF bursts <= 7 vs the invalid-word abort).
pub struct Faulter {
    pub spacing: usize,
    pub rate: u8, // chance per eligible word = rate/256
    pub allow_ff: bool,
    since: usize,
    pub n: FaultCounts,
}

impl Faulter {
    pub fn new(spacing: usize, rate: u8, allow_ff: bool) -> Self {
        Self { spacing, rate, allow_ff, since: 0, n: FaultCounts::default() }
    }
    pub fn apply(&mut self, src: &mut ByteSrc, w: &mut Vec<u32>) {
        let mut out = Vec::with_capacity(w.len() + 2);
        let mut i = 0;
        while i < w.len() {
            self.n.words_seen += 1;
            self.since += 1;
            if self.since < self.spacing || src.next() >= self.rate {
                out.push(w[i]);
                i += 1;
                continue;
            }
            self.since = 0;
            let kind = src.next() % if self.allow_ff { 4 } else { 3 };
            match kind {
                0 => {
                    let bit = src.next() % 32;
                    out.push(w[i] ^ (1u32 << bit));
                    self.n.flips += 1;
                    i += 1;
                }
                1 => {
                    let k = 1 + (src.next() % 3) as usize;
                    i += k.min(w.len() - i);
                    self.n.deletes += 1;
                }
                2 => {
                    out.push(w[i]);
                    out.push(w[i]);
                    self.n.dups += 1;
                    i += 1;
                }
                _ => {
                    let k = 1 + (src.next() % 7) as usize;
                    for _ in 0..k.min(w.len() - i) {
                        out.push(0xFFFF_FFFF);
                        i += 1;
                    }
                    self.n.ff_bursts += 1;
                }
            }
        }
        *w = out;
    }
}

// ======================================================================= exactly-once scenario
#[derive(Debug, Default, Clone)]
pub struct EoReport {
    pub sent_h2r: u32,
    pub sent_r2h: u32,
    pub got_h2r: u32,
    pub got_r2h: u32,
    pub resets: bool,
    pub frames: u64,
    pub faults_to_rom: FaultCounts,
    pub faults_to_host: FaultCounts,
}

fn msg(idx: u32, len: usize) -> Vec<u8> {
    let mut p = idx.to_le_bytes().to_vec();
    p.extend((0..len).map(|k| (idx as usize * 13 + k * 7) as u8));
    p
}
fn check_msg(p: &[u8]) -> Option<u32> {
    if p.len() < 4 {
        return None;
    }
    let idx = u32::from_le_bytes([p[0], p[1], p[2], p[3]]);
    (p[4..] == msg(idx, p.len() - 4)[4..]).then_some(idx)
}

const T_TEST_H2R: u8 = 0x70;
const T_TEST_R2H: u8 = 0x71;

/// Session up, then `fault_frames` frames of mixed traffic in both directions with
/// faults, then a clean drain. Checks: every delivered message intact, delivered
/// exactly once and in order; with no session reset, everything sent is delivered.
pub fn exactly_once(src: &mut ByteSrc, seed: u32, fault_frames: u32, spacing: usize) -> Result<EoReport, String> {
    let mut h = Harness::new(seed);
    h.run_until(400, |h| h.state() == ST_SESSION).ok_or("no session")?;
    h.run(10);
    let hellos0 = h.drv.link.stats.hellos;
    let sessions0 = h.ls().sessions;
    let rate = 8 + src.next() % 48;
    let mut f_rom = Faulter::new(spacing, rate, true);
    let mut f_host = Faulter::new(spacing, rate, false);
    let mut rep = EoReport::default();
    let (mut next_h2r, mut next_r2h) = (0u32, 0u32);
    let (mut last_h2r, mut last_r2h): (Option<u32>, Option<u32>) = (None, None);
    let max_msgs = 120u32;

    let total = fault_frames + 2400;
    for f in 0..total {
        let faulting = f < fault_frames;
        // traffic
        if faulting {
            let b = src.next();
            for _ in 0..(b & 3) {
                if next_h2r < max_msgs && h.drv.link.backlog() < 40 {
                    let len = (src.next() as usize * 4) % 600;
                    h.drv.link.send(T_TEST_H2R, msg(next_h2r, len));
                    next_h2r += 1;
                }
            }
            for _ in 0..((b >> 2) & 3) {
                if next_r2h < max_msgs && h.sim.can_send() {
                    let len = (src.next() as usize * 2) % 500;
                    if h.sim.send(T_TEST_R2H, &msg(next_r2h, len)) {
                        next_r2h += 1;
                    }
                }
            }
        }
        // one frame, with faults applied inline
        let mut w = h.sim.run_frame();
        if faulting {
            f_host.apply(src, &mut w);
        }
        h.drv.transport.from_rom.extend(w);
        h.frame += 1;
        h.drv.transport.max_depth = h.max_depth.saturating_sub(h.sim.rx_depth());
        let now = h.now_ms();
        h.drv.step(now);
        let mut out: Vec<u32> = h.drv.transport.to_rom.drain(..).collect();
        if faulting {
            f_rom.apply(src, &mut out);
        }
        h.sim.push_rx(&out);

        let resets = h.drv.link.stats.hellos != hellos0 || h.ls().sessions != sessions0;
        // deliveries
        while let Some((ty, p)) = h.sim.recv() {
            if ty != T_TEST_H2R {
                continue;
            }
            let idx = check_msg(&p).ok_or_else(|| format!("corrupt H->R message delivered: {p:?}"))?;
            if let Some(l) = last_h2r {
                if idx <= l {
                    return Err(format!("H->R duplicate/reorder: {idx} after {l} (frame {f})"));
                }
                if idx != l + 1 && !resets {
                    return Err(format!("H->R gap without reset: {idx} after {l} (frame {f})"));
                }
            } else if idx != 0 && !resets {
                return Err(format!("H->R first delivered {idx} (frame {f})"));
            }
            last_h2r = Some(idx);
            rep.got_h2r += 1;
        }
        for (ty, p) in h.drv.app.other.drain(..) {
            if ty != T_TEST_R2H {
                continue;
            }
            let idx = check_msg(&p).ok_or_else(|| format!("corrupt R->H message delivered: {p:?}"))?;
            if let Some(l) = last_r2h {
                if idx <= l {
                    return Err(format!("R->H duplicate/reorder: {idx} after {l} (frame {f})"));
                }
                if idx != l + 1 && !resets {
                    return Err(format!("R->H gap without reset: {idx} after {l} (frame {f})"));
                }
            } else if idx != 0 && !resets {
                return Err(format!("R->H first delivered {idx} (frame {f})"));
            }
            last_r2h = Some(idx);
            rep.got_r2h += 1;
        }
        if !faulting && rep.got_h2r == next_h2r && rep.got_r2h == next_r2h {
            break;
        }
    }
    rep.sent_h2r = next_h2r;
    rep.sent_r2h = next_r2h;
    rep.resets = h.drv.link.stats.hellos != hellos0 || h.ls().sessions != sessions0;
    rep.frames = h.frame;
    rep.faults_to_rom = f_rom.n;
    rep.faults_to_host = f_host.n;
    if !rep.resets && (rep.got_h2r != next_h2r || rep.got_r2h != next_r2h) {
        return Err(format!("not all delivered after drain: {rep:?}\nrom {:?}\nhost {:?}", h.ls(), h.drv.link.stats));
    }
    Ok(rep)
}

// ======================================================================= M7: 3-transport suite
use crate::transport::emu_hook::EmuHook;
use crate::transport::serial_port::{sim::{duplex, HostEnd, MockRp2040}, StreamTransport};
use crate::transport::LinkTransport;

/// The ROM-side half of a transport: moves one frame of ROM words to the host side and the
/// host's words back to the ROM, the way the real path does (M7 criterion 3).
pub trait Wire {
    type T: LinkTransport;
    fn make(seed: u32) -> (Self::T, Self) where Self: Sized;
    fn name() -> &'static str where Self: Sized;
    /// Before the host step: this frame's ROM words; `rom_room` = free ROM RX ring words.
    fn rom_to_host(&mut self, t: &mut Self::T, w: Vec<u32>, rom_room: usize);
    /// After the host step: words for the ROM (at most `rom_room`).
    fn host_to_rom(&mut self, t: &mut Self::T, rom_room: usize) -> Vec<u32>;
    fn unplug(&mut self, _t: &mut Self::T, _on: bool) {}
}

/// `MockTransport` (direct queues).
pub struct MockWire;
impl Wire for MockWire {
    type T = MockTransport;
    fn make(_: u32) -> (MockTransport, Self) { (MockTransport::default(), MockWire) }
    fn name() -> &'static str { "mock" }
    fn rom_to_host(&mut self, t: &mut MockTransport, w: Vec<u32>, rom_room: usize) { t.from_rom.extend(w); t.max_depth = rom_room; }
    fn host_to_rom(&mut self, t: &mut MockTransport, _: usize) -> Vec<u32> { t.to_rom.drain(..).collect() }
    fn unplug(&mut self, t: &mut MockTransport, on: bool) { t.attached = !on; }
}

/// `EmuHook`: one JS pump round trip per frame (`begin(tx, room)` … `finish()`).
pub struct EmuWire;
impl Wire for EmuWire {
    type T = EmuHook;
    fn make(_: u32) -> (EmuHook, Self) { (EmuHook::new(), EmuWire) }
    fn name() -> &'static str { "emu_hook" }
    fn rom_to_host(&mut self, t: &mut EmuHook, w: Vec<u32>, rom_room: usize) { t.begin(&w, rom_room); }
    fn host_to_rom(&mut self, t: &mut EmuHook, _: usize) -> Vec<u32> { t.finish() }
    fn unplug(&mut self, t: &mut EmuHook, on: bool) { t.set_attached(!on); }
}

/// `StreamTransport` over the in-process duplex stream with the RP2040 firmware simulator.
pub struct SerialWire { pub dev: MockRp2040 }
impl Wire for SerialWire {
    type T = StreamTransport<HostEnd>;
    fn make(seed: u32) -> (StreamTransport<HostEnd>, Self) { let (h, d) = duplex(); (StreamTransport::new(h), SerialWire { dev: MockRp2040::new(d, seed) }) }
    fn name() -> &'static str { "serial(mock)" }
    fn rom_to_host(&mut self, _: &mut StreamTransport<HostEnd>, w: Vec<u32>, _: usize) { self.dev.rom_words(&w); }
    fn host_to_rom(&mut self, _: &mut StreamTransport<HostEnd>, rom_room: usize) -> Vec<u32> { self.dev.clock_out(rom_room) }
    fn unplug(&mut self, _: &mut StreamTransport<HostEnd>, on: bool) { self.dev.unplug(on); }
}

/// C ROM link layer ⇄ `Wire` ⇄ Rust HostLink + HostApp, generic over the transport.
pub struct WireHarness<W: Wire> { pub sim: RomSim, pub drv: LinkDriver<W::T>, pub wire: W, pub frame: u64, pub max_depth: usize }

impl<W: Wire> WireHarness<W> {
    pub fn new(seed: u32) -> Self {
        let (t, wire) = W::make(seed);
        Self { sim: RomSim::new(seed), drv: LinkDriver::new(t), wire, frame: 0, max_depth: 128 }
    }
    pub fn step(&mut self) {
        let w = self.sim.run_frame();
        self.frame += 1;
        let room = self.max_depth.saturating_sub(self.sim.rx_depth());
        self.wire.rom_to_host(&mut self.drv.transport, w, room);
        let now = self.frame * 16742 / 1000;
        self.drv.step(now);
        let room = self.max_depth.saturating_sub(self.sim.rx_depth());
        let out = self.wire.host_to_rom(&mut self.drv.transport, room);
        self.sim.push_rx(&out);
    }
    pub fn run(&mut self, n: u32) { for _ in 0..n { self.step(); } }
    pub fn run_until(&mut self, max: u32, mut cond: impl FnMut(&mut Self) -> bool) -> Option<u32> {
        for i in 0..max { if cond(self) { return Some(i); } self.step(); }
        if cond(self) { Some(max) } else { None }
    }
    pub fn state(&self) -> u32 { self.sim.stats().0.state }
    /// Link cable between the ROM and the adapter/emulator (the USB side stays).
    pub fn cable(&mut self, attached: bool) { self.sim.set_attached(attached); }
    pub fn ls(&self) -> LinkStats { self.sim.stats().0 }
}
