use std::collections::VecDeque;

use super::LinkBackend;

/// M2 mock: every word received from the ROM is sent back unchanged, in order.
/// Words that do not fit in the RX ring's room wait here (never dropped).
#[derive(Default)]
pub struct Loopback {
    queue: VecDeque<u32>,
}

impl LinkBackend for Loopback {
    fn pump(&mut self, tx: &[u32], room: usize, out: &mut Vec<u32>) {
        self.queue.extend(tx.iter().copied());
        let n = room.min(self.queue.len());
        out.extend(self.queue.drain(..n));
    }
    fn name(&self) -> &'static str {
        "loopback"
    }
    fn pending(&self) -> usize {
        self.queue.len()
    }
}
