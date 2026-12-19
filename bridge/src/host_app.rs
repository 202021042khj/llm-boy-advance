//! Minimal host application for M3 (mock provider side of T7): answers ECHO_REQ,
//! accepts CHAT_SEND with msg_id de-duplication, and sends STATE_SYNC on resume.
use std::collections::BTreeSet;
use std::sync::Arc;

use crate::chat::ChatEngine;

use crate::protocol::consts::*;
use crate::protocol::msg::{chat_accept, state_sync, ChatSend};
use crate::protocol::session::{HostLink, LinkEvent};

#[derive(Default, Debug, Clone)]
pub struct HostAppStats {
    pub echo_pkts: u64,
    pub echo_bytes: u64,
    pub chat_rx: u64,
    pub chat_dup: u64,
    pub sessions_resumed: u64,
    pub sessions_new: u64,
    pub link_lost: u64,
    pub last_epoch: u16,
    pub last_resumed: bool,
}

#[derive(Default)]
pub struct HostApp {
    accepted: BTreeSet<u16>,
    pub last_msg_accepted: u16,
    pub stats: HostAppStats,
    pub accepted_log: Vec<u16>,
    /// Test knobs (deadlock scenarios): drop ECHO_REQ silently / never send STATE_SYNC.
    pub ignore_echo: bool,
    pub suppress_state_sync: bool,
    /// Other packets received (for tests).
    pub other: Vec<(u8, Vec<u8>)>,
    /// M4 chat engine (providers). None = M3 behaviour (accept-only mock).
    pub engine: Option<Arc<ChatEngine>>,
}

impl HostApp {
    pub fn step(&mut self, link: &mut HostLink) {
        while let Some(ev) = link.poll_event() {
            match ev {
                LinkEvent::SessionStarted { epoch, resumed, hello, .. } => {
                    if let Some(e) = &self.engine { e.link_lost(); e.on_session(&hello); }
                    self.stats.last_epoch = epoch;
                    self.stats.last_resumed = resumed;
                    if resumed {
                        self.stats.sessions_resumed += 1;
                    } else {
                        self.stats.sessions_new += 1;
                    }
                    if !self.suppress_state_sync {
                        link.send(T_STATE_SYNC, state_sync(self.last_msg_accepted, if resumed { 0x03 } else { 0 }));
                    }
                }
                LinkEvent::LinkLost => { self.stats.link_lost += 1; if let Some(e) = &self.engine { e.link_lost(); } }
                LinkEvent::LinkBack => {}
            }
        }
        while let Some(p) = link.recv() {
            match p.ty {
                T_ECHO_REQ if self.ignore_echo => {}
                T_ECHO_REQ => {
                    self.stats.echo_pkts += 1;
                    self.stats.echo_bytes += p.payload.len() as u64;
                    link.send(T_ECHO_RSP, p.payload);
                }
                T_CHAT_SEND if self.engine.is_some() => {
                    if let Some(c) = ChatSend::decode(&p.payload) {
                        self.stats.chat_rx += 1;
                        if self.accepted.insert(c.msg_id) { self.accepted_log.push(c.msg_id); } else { self.stats.chat_dup += 1; }
                        self.last_msg_accepted = self.last_msg_accepted.max(c.msg_id);
                    }
                    self.engine.as_ref().unwrap().on_packet(p.ty, &p.payload);
                }
                T_CHAT_SEND => {
                    let Some(c) = ChatSend::decode(&p.payload) else { continue };
                    self.stats.chat_rx += 1;
                    let status = if self.accepted.insert(c.msg_id) {
                        self.accepted_log.push(c.msg_id);
                        self.last_msg_accepted = self.last_msg_accepted.max(c.msg_id);
                        0
                    } else {
                        self.stats.chat_dup += 1;
                        3
                    };
                    link.send(T_CHAT_ACCEPT, chat_accept(c.msg_id, status, 1, c.msg_id));
                }
                _ => {
                    let handled = self.engine.as_ref().map(|e| e.on_packet(p.ty, &p.payload)).unwrap_or(false);
                    if !handled { self.other.push((p.ty, p.payload)); }
                }
            }
        }
        if let Some(e) = &self.engine {
            e.set_tick(link.ticks as u64);
            if link.in_session() { for (ty, pl) in e.poll() { link.send(ty, pl); } }
        }
    }
}
