//! In-memory transport for tests: a test (or `romsim`) plays the ROM side by
//! filling `from_rom` and draining `to_rom`. `max_depth` models the emulator's
//! RX lead-depth limit.
use std::collections::VecDeque;

use super::{LinkTransport, TransportKind};

pub struct MockTransport {
    pub from_rom: VecDeque<u32>,
    pub to_rom: VecDeque<u32>,
    pub max_depth: usize,
    pub attached: bool,
}

impl Default for MockTransport {
    fn default() -> Self {
        Self { from_rom: VecDeque::new(), to_rom: VecDeque::new(), max_depth: crate::protocol::consts::EMU_RX_DEPTH, attached: true }
    }
}

impl LinkTransport for MockTransport {
    fn push_rx_words(&mut self, w: &[u32]) -> usize {
        let n = w.len().min(self.rx_room());
        self.to_rom.extend(&w[..n]);
        n
    }
    fn pull_tx_words(&mut self, out: &mut Vec<u32>) {
        out.extend(self.from_rom.drain(..));
    }
    fn rx_room(&self) -> usize {
        self.max_depth.saturating_sub(self.to_rom.len())
    }
    fn attached(&self) -> bool {
        self.attached
    }
    fn kind(&self) -> TransportKind {
        TransportKind::Mock
    }
}
