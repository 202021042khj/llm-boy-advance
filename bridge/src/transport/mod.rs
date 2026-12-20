//! Link transports (spec §9.6). A transport moves raw u32 words between the ROM
//! side (emulator SIO driver or RP2040 adapter) and the host protocol.
pub mod emu_hook;
pub mod mock;
/// RP2040 USB-CDC: `StreamTransport` over any `Read + Write` (always built, so the mock
/// adapter tests run without the `hw` feature); `SerialPortTransport` needs `hw`.
pub mod serial_port;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransportKind {
    Emulator,
    UsbAdapter,
    Mock,
}

pub trait LinkTransport: Send {
    /// Words for the ROM. Returns how many were accepted (lead-depth limit, §9.4 #6).
    fn push_rx_words(&mut self, w: &[u32]) -> usize;
    /// Words the ROM sent since the last call.
    fn pull_tx_words(&mut self, out: &mut Vec<u32>);
    /// How many words `push_rx_words` would accept now (M3 addition to the §9.6 trait).
    fn rx_room(&self) -> usize;
    fn attached(&self) -> bool;
    fn kind(&self) -> TransportKind;
}
