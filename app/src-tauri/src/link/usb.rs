//! Real GBA over the USB link adapter (Raspberry Pi Pico, firmware/pico-link).
//!
//! A background thread runs the same LBA-Link host stack as the emulator path
//! (`LinkDriver` + the shared `ChatEngine`) over `SerialPortTransport`. While it runs, the
//! emulator gets no link words, so exactly one GBA talks to the engine. When the adapter is
//! unplugged the thread keeps reopening the port; LBA-Link resumes the session.
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use lba_bridge::chat::ChatEngine;
use lba_bridge::driver::LinkDriver;
use lba_bridge::transport::serial_port::SerialPortTransport;
use lba_bridge::transport::LinkTransport;

#[derive(Default, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UsbStatus {
    pub port: String,
    /// Port open and the adapter answering.
    pub attached: bool,
    /// A GBA has completed HELLO on this link.
    pub in_session: bool,
    pub bytes_in: u64,
    pub bytes_out: u64,
    pub error: Option<String>,
}

pub struct UsbLink {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
    status: Arc<Mutex<UsbStatus>>,
}

impl UsbLink {
    pub fn start(port: String, engine: Option<Arc<ChatEngine>>) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let status = Arc::new(Mutex::new(UsbStatus { port: port.clone(), ..Default::default() }));
        let (s, st) = (stop.clone(), status.clone());
        let thread = std::thread::Builder::new()
            .name("lba-usb-link".into())
            .spawn(move || run(port, engine, s, st))
            .ok();
        Self { stop, thread, status }
    }

    pub fn status(&self) -> UsbStatus { self.status.lock().unwrap().clone() }
}

impl Drop for UsbLink {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(t) = self.thread.take() { let _ = t.join(); }
    }
}

fn run(port: String, engine: Option<Arc<ChatEngine>>, stop: Arc<AtomicBool>, status: Arc<Mutex<UsbStatus>>) {
    let t0 = Instant::now();
    while !stop.load(Ordering::Relaxed) {
        let t = match SerialPortTransport::open(&port) {
            Ok(t) => t,
            Err(e) => {
                let mut s = status.lock().unwrap();
                s.attached = false;
                s.in_session = false;
                s.error = Some(e);
                drop(s);
                std::thread::sleep(Duration::from_secs(1));
                continue;
            }
        };
        let mut drv = LinkDriver::new(t);
        drv.app.engine = engine.clone();
        status.lock().unwrap().error = None;
        // Each step blocks up to 1 ms in the port read (its timeout), which paces the loop.
        while !stop.load(Ordering::Relaxed) && drv.transport.attached() {
            drv.step(t0.elapsed().as_millis() as u64);
            let mut s = status.lock().unwrap();
            s.attached = true;
            s.in_session = drv.link.in_session();
            s.bytes_in = drv.transport.bytes_in;
            s.bytes_out = drv.transport.bytes_out;
        }
        let mut s = status.lock().unwrap();
        s.attached = false;
        s.in_session = false;
        if !stop.load(Ordering::Relaxed) { s.error = Some("adapter disconnected; retrying".into()); }
        drop(s);
        std::thread::sleep(Duration::from_millis(500));
    }
}

/// Saved choice: the adapter's port, reopened on the next start.
fn saved_path() -> std::path::PathBuf { super::config_dir().join("usb-link.json") }

pub fn saved_port() -> Option<String> {
    let s = std::fs::read_to_string(saved_path()).ok()?;
    serde_json::from_str::<serde_json::Value>(&s).ok()?.get("port")?.as_str().map(str::to_string)
}

pub fn save_port(port: Option<&str>) {
    let p = saved_path();
    match port {
        Some(port) => { let _ = std::fs::write(&p, serde_json::json!({ "port": port }).to_string()); }
        None => { let _ = std::fs::remove_file(&p); }
    }
}

/// Ports for Settings: (name, looks like our adapter).
pub fn ports() -> Vec<(String, bool)> { SerialPortTransport::list_detailed() }
