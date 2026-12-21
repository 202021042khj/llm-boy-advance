//! RP2040 USB-CDC transport (spec §9.6, M7 criterion 3).
//!
//! `StreamTransport<S>` is the transport over any `Read + Write` byte stream; the `hw`
//! feature adds `SerialPortTransport` (= a `serialport` port) on top. Tests use
//! `sim::duplex()` + `sim::MockRp2040`, an in-process RP2040 firmware framing simulator, so
//! the transport is exercised without a real RP2040 or a virtual COM driver.
//!
//! Adapter framing (v1, open item #7 decided for M7): USB CDC is an ordered, reliable byte
//! stream, so there is no COBS layer. Both directions carry raw u32 words, little endian,
//! 4 bytes each, with no header; a read may end in the middle of a word (the remainder is
//! kept). The adapter firmware queues host words (at most `ADAPTER_DEPTH`) and clocks one of
//! them out for every word the ROM (clock master) sends; with an empty queue it answers the
//! ROM with 0x00000000 (NULL word, §8.2). Every ROM word goes up to the host as-is, so the
//! host counts arrivals to free adapter credit.
use std::io::{ErrorKind, Read, Write};

use super::{LinkTransport, TransportKind};

/// Host words the adapter firmware can hold (RP2040 SRAM ring), like the llm-sio RX lead depth.
pub const ADAPTER_DEPTH: usize = 128;
/// USB product string of the adapter firmware (firmware/pico-link/src/usb_descriptors.c).
pub const ADAPTER_PRODUCT: &str = "LLM Boy Advance Link";

pub struct StreamTransport<S: Read + Write + Send> {
    port: S,
    partial: Vec<u8>,
    in_flight: usize,
    attached: bool,
    pub bytes_in: u64,
    pub bytes_out: u64,
}

impl<S: Read + Write + Send> StreamTransport<S> {
    pub fn new(port: S) -> Self {
        Self { port, partial: Vec::new(), in_flight: 0, attached: true, bytes_in: 0, bytes_out: 0 }
    }
    pub fn get_mut(&mut self) -> &mut S { &mut self.port }
}

impl<S: Read + Write + Send> LinkTransport for StreamTransport<S> {
    fn push_rx_words(&mut self, w: &[u32]) -> usize {
        if !self.attached { return 0; }
        let n = w.len().min(self.rx_room());
        if n == 0 { return 0; }
        let mut b = Vec::with_capacity(n * 4);
        for x in &w[..n] { b.extend_from_slice(&x.to_le_bytes()); }
        match self.port.write_all(&b).and_then(|_| self.port.flush()) {
            Ok(()) => { self.in_flight += n; self.bytes_out += b.len() as u64; n }
            Err(_) => { self.attached = false; 0 }
        }
    }
    fn pull_tx_words(&mut self, out: &mut Vec<u32>) {
        let mut buf = [0u8; 4096];
        loop {
            match self.port.read(&mut buf) {
                Ok(0) => break,
                Ok(k) => { self.partial.extend_from_slice(&buf[..k]); self.bytes_in += k as u64; if k < buf.len() { break; } }
                Err(e) if matches!(e.kind(), ErrorKind::TimedOut | ErrorKind::WouldBlock | ErrorKind::Interrupted) => break,
                Err(_) => { self.attached = false; break; }
            }
        }
        let whole = self.partial.len() / 4 * 4;
        for c in self.partial[..whole].chunks_exact(4) { out.push(u32::from_le_bytes([c[0], c[1], c[2], c[3]])); }
        self.partial.drain(..whole);
        // every ROM word clocked one adapter word out (or a NULL when the queue was empty)
        self.in_flight = self.in_flight.saturating_sub(whole / 4);
    }
    fn rx_room(&self) -> usize { ADAPTER_DEPTH.saturating_sub(self.in_flight) }
    fn attached(&self) -> bool { self.attached }
    fn kind(&self) -> TransportKind { TransportKind::UsbAdapter }
}

/// Real RP2040 adapter over a serial port (USB CDC: the baud rate is ignored by the device).
#[cfg(feature = "hw")]
pub type SerialPortTransport = StreamTransport<Box<dyn serialport::SerialPort>>;

#[cfg(feature = "hw")]
impl StreamTransport<Box<dyn serialport::SerialPort>> {
    pub fn open(path: &str) -> Result<Self, String> {
        let mut port = serialport::new(path, 115_200).timeout(std::time::Duration::from_millis(1)).open().map_err(|e| e.to_string())?;
        // The adapter only answers the GBA while a host holds the port open (DTR set); not every
        // OS raises DTR on open.
        let _ = port.write_data_terminal_ready(true);
        Ok(Self::new(port))
    }
    /// Serial ports the OS reports (Settings > Transport > Serial (COM)).
    pub fn list() -> Vec<String> {
        Self::list_detailed().into_iter().map(|(p, _)| p).collect()
    }
    /// Serial ports, each with "this is an LLM Boy Advance link adapter" (USB product string
    /// `ADAPTER_PRODUCT`; not every OS reports it, so a port can still be picked by hand).
    pub fn list_detailed() -> Vec<(String, bool)> {
        serialport::available_ports()
            .map(|v| v.into_iter().map(|p| {
                let ours = matches!(&p.port_type, serialport::SerialPortType::UsbPort(u)
                    if u.product.as_deref().is_some_and(|s| s.contains(ADAPTER_PRODUCT)));
                (p.port_name, ours)
            }).collect())
            .unwrap_or_default()
    }
}

/// In-process duplex byte stream and RP2040 firmware framing simulator (tests, no hardware).
pub mod sim {
    use std::collections::VecDeque;
    use std::io::{ErrorKind, Read, Write};
    use std::sync::{Arc, Mutex};

    type Pipe = Arc<Mutex<VecDeque<u8>>>;

    /// Host end of the duplex stream (what `serialport` would give the host).
    pub struct HostEnd { rx: Pipe, tx: Pipe, pub unplugged: Arc<Mutex<bool>> }
    /// Device end, owned by the simulated firmware.
    pub struct DeviceEnd { rx: Pipe, tx: Pipe, unplugged: Arc<Mutex<bool>> }

    pub fn duplex() -> (HostEnd, DeviceEnd) {
        let a: Pipe = Arc::default();
        let b: Pipe = Arc::default();
        let u = Arc::new(Mutex::new(false));
        (HostEnd { rx: a.clone(), tx: b.clone(), unplugged: u.clone() }, DeviceEnd { rx: b, tx: a, unplugged: u })
    }

    impl Read for HostEnd {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            if *self.unplugged.lock().unwrap() { return Err(std::io::Error::new(ErrorKind::BrokenPipe, "unplugged")); }
            let mut q = self.rx.lock().unwrap();
            if q.is_empty() { return Err(std::io::Error::new(ErrorKind::TimedOut, "no data")); }
            let n = buf.len().min(q.len());
            for (i, b) in q.drain(..n).enumerate() { buf[i] = b; }
            Ok(n)
        }
    }
    impl Write for HostEnd {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            if *self.unplugged.lock().unwrap() { return Err(std::io::Error::new(ErrorKind::BrokenPipe, "unplugged")); }
            self.tx.lock().unwrap().extend(buf);
            Ok(buf.len())
        }
        fn flush(&mut self) -> std::io::Result<()> { Ok(()) }
    }

    /// RP2040 adapter firmware model: USB CDC bytes ⇄ word queue ⇄ the ROM's SPI clock.
    /// USB packets are cut at arbitrary byte boundaries (`chunk` cycle) so the host's word
    /// reassembly is exercised.
    pub struct MockRp2040 {
        pub end: DeviceEnd,
        partial: Vec<u8>,
        pub queue: VecDeque<u32>,
        pub depth_max_seen: usize,
        pub nulls_sent: u64,
        chunk_seed: u32,
    }

    impl MockRp2040 {
        pub fn new(end: DeviceEnd, seed: u32) -> Self {
            Self { end, partial: vec![], queue: VecDeque::new(), depth_max_seen: 0, nulls_sent: 0, chunk_seed: seed | 1 }
        }
        pub fn unplug(&mut self, on: bool) { *self.end.unplugged.lock().unwrap() = on; if on { self.queue.clear(); self.partial.clear(); } }
        fn next_chunk(&mut self) -> usize { let mut x = self.chunk_seed; x ^= x << 13; x ^= x >> 17; x ^= x << 5; self.chunk_seed = x; 1 + (x % 63) as usize }
        /// USB OUT: drain host bytes into the word queue.
        pub fn poll_usb(&mut self) {
            let bytes: Vec<u8> = self.end.rx.lock().unwrap().drain(..).collect();
            self.partial.extend(bytes);
            let whole = self.partial.len() / 4 * 4;
            for c in self.partial[..whole].chunks_exact(4) { self.queue.push_back(u32::from_le_bytes([c[0], c[1], c[2], c[3]])); }
            self.partial.drain(..whole);
            self.depth_max_seen = self.depth_max_seen.max(self.queue.len());
        }
        /// Words for the ROM's RX side this frame (at most `room`), one per clocked word.
        pub fn clock_out(&mut self, room: usize) -> Vec<u32> {
            self.poll_usb();
            let n = room.min(self.queue.len());
            self.queue.drain(..n).collect()
        }
        /// USB IN: the ROM's words go up to the host in odd-sized USB packets.
        pub fn rom_words(&mut self, w: &[u32]) {
            if *self.end.unplugged.lock().unwrap() { return; }
            let mut bytes: Vec<u8> = Vec::with_capacity(w.len() * 4);
            for x in w { bytes.extend_from_slice(&x.to_le_bytes()); }
            let mut i = 0;
            while i < bytes.len() {
                let n = self.next_chunk().min(bytes.len() - i);
                self.end.tx.lock().unwrap().extend(&bytes[i..i + n]);
                i += n;
            }
        }
    }

    impl Write for DeviceEnd {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> { self.tx.lock().unwrap().extend(buf); Ok(buf.len()) }
        fn flush(&mut self) -> std::io::Result<()> { Ok(()) }
    }
    impl Read for DeviceEnd {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            let mut q = self.rx.lock().unwrap();
            let n = buf.len().min(q.len());
            for (i, b) in q.drain(..n).enumerate() { buf[i] = b; }
            Ok(n)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn words_survive_odd_usb_packets_and_credit_returns() {
        let (h, d) = sim::duplex();
        let mut t = StreamTransport::new(h);
        let mut dev = sim::MockRp2040::new(d, 7);
        assert_eq!(t.rx_room(), ADAPTER_DEPTH);
        assert_eq!(t.push_rx_words(&(0..200).collect::<Vec<u32>>()), ADAPTER_DEPTH);
        assert_eq!(t.rx_room(), 0);
        let got = dev.clock_out(50);
        assert_eq!(got, (0..50).collect::<Vec<u32>>());
        dev.rom_words(&(1000..1050).collect::<Vec<u32>>());
        let mut out = vec![];
        t.pull_tx_words(&mut out);
        assert_eq!(out, (1000..1050).collect::<Vec<u32>>());
        assert_eq!(t.rx_room(), 50);
        dev.unplug(true);
        t.pull_tx_words(&mut out);
        assert!(!t.attached());
    }
}
