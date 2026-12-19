//! M3 backend: LBA-Link v1 host protocol over the llm-sio emulator transport.
use std::sync::Arc;
use std::time::Instant;

use lba_bridge::chat::ChatEngine;

use lba_bridge::driver::LinkDriver;
use lba_bridge::protocol::session::HostSession;
use lba_bridge::transport::emu_hook::EmuHook;

use super::LinkBackend;

pub struct ProtocolBackend {
    drv: LinkDriver<EmuHook>,
    t0: Instant,
}

impl ProtocolBackend {
    pub fn new(engine: Option<Arc<ChatEngine>>) -> Self {
        let mut drv = LinkDriver::new(EmuHook::new());
        drv.app.engine = engine;
        Self { drv, t0: Instant::now() }
    }
}

impl LinkBackend for ProtocolBackend {
    fn pump(&mut self, tx: &[u32], room: usize, out: &mut Vec<u32>) {
        self.drv.transport.begin(tx, room);
        self.drv.step(self.t0.elapsed().as_millis() as u64);
        out.extend(self.drv.transport.finish());
    }
    fn name(&self) -> &'static str {
        "lba-link-v1"
    }
    fn pending(&self) -> usize {
        self.drv.link.backlog()
    }
    fn extra(&self) -> serde_json::Value {
        let l = &self.drv.link;
        let a = &self.drv.app;
        let mut host = serde_json::Map::new();
        for (k, v) in l.stats.fields() {
            host.insert(k.into(), v.into());
        }
        let (epoch, session) = match l.session {
            HostSession::Active { epoch, host_session } => (epoch as u64, host_session as u64),
            HostSession::None => (0, 0),
        };
        serde_json::json!({
            "host": host,
            "ticks": l.ticks,
            "inSession": l.in_session(),
            "lost": l.lost(),
            "epoch": epoch,
            "hostSession": session,
            "unacked": l.unacked(),
            "app": {
                "echoPkts": a.stats.echo_pkts, "echoBytes": a.stats.echo_bytes,
                "chatRx": a.stats.chat_rx, "chatDup": a.stats.chat_dup,
                "accepted": a.accepted_log,
                "sessionsNew": a.stats.sessions_new, "sessionsResumed": a.stats.sessions_resumed,
                "lastResumed": a.stats.last_resumed, "lastEpoch": a.stats.last_epoch,
                "linkLost": a.stats.link_lost,
            },
            "chat": a.engine.as_ref().map(|e| serde_json::to_value(e.stats()).unwrap()),
        })
    }
}
