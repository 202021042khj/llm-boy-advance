//! RP2040 USB-CDC transport (feature "hw"). Compile-only in M3 (spec M3 scope).
//! Framing assumed for the adapter firmware (M7): raw u32 LE words both ways;
//! the adapter keeps its own RX lead depth, reported as `ADAPTER_DEPTH` here.
use std::io::{Read, Write};
use std::time::Duration;

use super::{LinkTransport, TransportKind};

const ADAPTER_DEPTH: usize = 128;

pub struct SerialPortTransport {
    port: Box<dyn serialport::SerialPort>,
    partial: Vec<u8>,
    in_flight: usize,
    attached: bool,
}

impl SerialPortTransport {
    pub fn open(path: &str) -> Result<Self, String> {
        let port = serialport::new(path, 115_200).timeout(Duration::from_millis(1)).open().map_err(|e| e.to_string())?;
        Ok(Self { port, partial: Vec::new(), in_flight: 0, attached: true })
    }
}

impl LinkTransport for SerialPortTransport {
    fn push_rx_words(&mut self, w: &[u32]) -> usize {
        let n = w.len().min(self.rx_room());
        let mut b = Vec::with_capacity(n * 4);
        for x in &w[..n] {
            b.extend_from_slice(&x.to_le_bytes());
        }
        match self.port.write_all(&b) {
            Ok(()) => {
                self.in_flight += n;
                n
            }
            Err(_) => {
                self.attached = false;
                0
            }
        }
    }
    fn pull_tx_words(&mut self, out: &mut Vec<u32>) {
        let mut buf = [0u8; 4096];
        match self.port.read(&mut buf) {
            Ok(k) => self.partial.extend_from_slice(&buf[..k]),
            Err(e) if e.kind() == std::io::ErrorKind::TimedOut => {}
            Err(_) => self.attached = false,
        }
        let whole = self.partial.len() / 4 * 4;
        for c in self.partial[..whole].chunks_exact(4) {
            out.push(u32::from_le_bytes([c[0], c[1], c[2], c[3]]));
        }
        self.partial.drain(..whole);
        // every ROM word clocks one adapter word out
        self.in_flight = self.in_flight.saturating_sub(whole / 4);
    }
    fn rx_room(&self) -> usize {
        ADAPTER_DEPTH.saturating_sub(self.in_flight)
    }
    fn attached(&self) -> bool {
        self.attached
    }
    fn kind(&self) -> TransportKind {
        TransportKind::UsbAdapter
    }
}
