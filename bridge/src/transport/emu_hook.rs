//! mGBA WASM llm-sio transport. The JS pump (app/src/link/pump.ts) calls the
//! Tauri `link_pump` command with the TX-ring words and the RX-ring room; the
//! command hands them to `EmuHook::begin`, runs the driver step, and returns
//! `EmuHook::finish`. One round trip in flight at a time.
use super::{LinkTransport, TransportKind};

#[derive(Default)]
pub struct EmuHook {
    inbound: Vec<u32>,
    outbound: Vec<u32>,
    room: usize,
    attached: bool,
}

impl EmuHook {
    pub fn new() -> Self {
        Self { attached: true, ..Default::default() }
    }
    /// Start of a pump round trip: words from the TX ring and the RX-ring room.
    pub fn begin(&mut self, tx: &[u32], room: usize) {
        self.inbound.extend_from_slice(tx);
        self.room = room.min(crate::protocol::consts::EMU_RX_DEPTH);
        self.outbound.clear();
    }
    /// End of the round trip: words for the RX ring (at most `room`).
    pub fn finish(&mut self) -> Vec<u32> {
        std::mem::take(&mut self.outbound)
    }
    pub fn set_attached(&mut self, a: bool) {
        self.attached = a;
    }
}

impl LinkTransport for EmuHook {
    fn push_rx_words(&mut self, w: &[u32]) -> usize {
        let n = w.len().min(self.room);
        self.outbound.extend_from_slice(&w[..n]);
        self.room -= n;
        n
    }
    fn pull_tx_words(&mut self, out: &mut Vec<u32>) {
        out.append(&mut self.inbound);
    }
    fn rx_room(&self) -> usize {
        self.room
    }
    fn attached(&self) -> bool {
        self.attached
    }
    fn kind(&self) -> TransportKind {
        TransportKind::Emulator
    }
}
