//! Link layer between the JS SIO pump and the host side.
//!
//! The JS pump (app/src/link/pump.ts) calls `link_pump` once per tick with the
//! words the ROM sent (TX ring, GBA->host) and how many words the RX ring can
//! still take. The backend answers with up to `room` words for the ROM.
//!
//! M3: the default backend is `ProtocolBackend` (LBA-Link v1 host over the
//! EmuHook transport). `LBA_LINK_BACKEND=loopback` selects the M2 `Loopback` mock
//! (used by the M2 sio-test ROM).

mod loopback;
mod protocol;
pub mod usb;

use std::sync::Mutex;

pub use loopback::Loopback;
pub use protocol::ProtocolBackend;

/// One side of the emulated link cable, as seen by the JS pump.
pub trait LinkBackend: Send {
    /// Feed words the ROM sent; append at most `room` words for the ROM to `out`.
    fn pump(&mut self, tx: &[u32], room: usize, out: &mut Vec<u32>);
    /// Short name for status reports.
    fn name(&self) -> &'static str;
    /// Words queued for the ROM but not yet handed out (waiting for room).
    fn pending(&self) -> usize;
    /// Backend-specific status fields for LBA_STATUS.
    fn extra(&self) -> serde_json::Value {
        serde_json::Value::Null
    }
}

#[derive(Default, Clone, Copy, serde::Serialize)]
pub struct LinkCounters {
    pub pumps: u64,
    pub words_in: u64,
    pub words_out: u64,
}

pub struct LinkState {
    inner: Mutex<(Box<dyn LinkBackend>, LinkCounters)>,
    /// M4 chat engine shared with the settings/IME commands (None for the loopback backend).
    pub engine: Option<std::sync::Arc<lba_bridge::chat::ChatEngine>>,
    /// Real GBA over the USB link adapter. While set, the emulator gets no link words.
    usb: Mutex<Option<usb::UsbLink>>,
}

/// Bridge settings file (no secrets): $LBA_CONFIG, else the per-user app config dir.
pub fn config_path() -> std::path::PathBuf {
    if let Ok(p) = std::env::var("LBA_CONFIG") { return p.into(); }
    let home = std::env::var("HOME").or_else(|_| std::env::var("USERPROFILE")).unwrap_or_else(|_| ".".into());
    #[cfg(target_os = "macos")]
    let base = std::path::Path::new(&home).join("Library/Application Support");
    #[cfg(windows)]
    let base = std::path::PathBuf::from(std::env::var("APPDATA").unwrap_or(home));
    #[cfg(not(any(target_os = "macos", windows)))]
    let base = std::path::Path::new(&home).join(".config");
    base.join("llm-boy-advance").join("config.json")
}

/// App data folder (config, audit log, sessions): never allowed as or above a workspace.
pub fn config_dir() -> std::path::PathBuf { config_path().parent().map(|p| p.to_path_buf()).unwrap_or_default() }

/// M5: workspace from $LBA_WORKSPACE or the saved config; mode from $LBA_AGENT_MODE
/// (chat/agent/agent_edit/plan); text-protocol models from $LBA_TEXT_TOOLS (comma list).
fn init_agent(e: &lba_bridge::chat::ChatEngine) {
    let ws = std::env::var("LBA_WORKSPACE").ok().or_else(|| e.config().workspace.clone());
    if let Some(w) = ws { if let Err(err) = e.set_workspace(Some(std::path::Path::new(&w)), &[config_dir()]) { eprintln!("[agent] workspace {w}: {err}"); } }
    if let Ok(m) = std::env::var("LBA_AGENT_MODE") {
        use lba_bridge::policy::Mode;
        e.set_mode(match m.as_str() { "agent" => Mode::Agent, "agent_edit" => Mode::AgentEdit, "plan" => Mode::Plan, _ => Mode::Chat });
    }
    if let Ok(t) = std::env::var("LBA_TEXT_TOOLS") { e.set_text_tools(t.split(',').map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).collect()); }
}

impl LinkState {
    pub fn new() -> Self {
        let (backend, engine): (Box<dyn LinkBackend>, _) = match std::env::var("LBA_LINK_BACKEND").as_deref() {
            Ok("loopback") => (Box::new(Loopback::default()), None),
            _ => {
                let secrets: std::sync::Arc<dyn lba_bridge::security::secrets::SecretStore> =
                    std::sync::Arc::new(lba_bridge::security::secrets::KeyringStore::new());
                let e = lba_bridge::chat::ChatEngine::new(secrets, Some(config_path()));
                init_agent(&e);
                (Box::new(ProtocolBackend::new(Some(e.clone()))), Some(e))
            }
        };
        let s = Self { inner: Mutex::new((backend, LinkCounters::default())), engine, usb: Mutex::new(None) };
        if s.engine.is_some() { if let Some(p) = usb::saved_port() { s.usb_start(p); } }
        s
    }

    /// Switch the link to the USB adapter on port (and remember it).
    pub fn usb_start(&self, port: String) {
        let mut g = self.usb.lock().unwrap();
        *g = None;                                     // stop the old thread first
        usb::save_port(Some(&port));
        *g = Some(usb::UsbLink::start(port, self.engine.clone()));
    }

    /// Back to the emulator.
    pub fn usb_stop(&self) {
        *self.usb.lock().unwrap() = None;
        usb::save_port(None);
    }

    pub fn usb_status(&self) -> Option<usb::UsbStatus> { self.usb.lock().unwrap().as_ref().map(|u| u.status()) }

    #[cfg(test)]
    fn with(backend: Box<dyn LinkBackend>) -> Self {
        Self { inner: Mutex::new((backend, LinkCounters::default())), engine: None, usb: Mutex::new(None) }
    }

    pub fn pump(&self, tx: &[u32], room: usize) -> Vec<u32> {
        // A real GBA is on the link: the emulated one sees an empty port (NODEV).
        if self.usb.lock().unwrap().is_some() { return Vec::new(); }
        let mut g = self.inner.lock().unwrap();
        let (backend, c) = &mut *g;
        let mut out = Vec::with_capacity(room.min(tx.len() + backend.pending()));
        backend.pump(tx, room, &mut out);
        debug_assert!(out.len() <= room);
        c.pumps += 1;
        c.words_in += tx.len() as u64;
        c.words_out += out.len() as u64;
        out
    }

    pub fn snapshot(&self) -> serde_json::Value {
        let g = self.inner.lock().unwrap();
        serde_json::json!({
            "backend": g.0.name(),
            "pending": g.0.pending(),
            "pumps": g.1.pumps,
            "wordsIn": g.1.words_in,
            "wordsOut": g.1.words_out,
            "proto": g.0.extra(),
        })
    }
}

/// Request body: raw LE bytes `[u32 room][u32 tx_words...]`.
/// Response: raw LE bytes `[u32 rx_words...]` (at most `room`).
pub fn decode_request(body: &[u8]) -> Result<(usize, Vec<u32>), String> {
    if body.len() < 4 || body.len() % 4 != 0 {
        return Err(format!("link_pump: bad body length {}", body.len()));
    }
    let mut words = body.chunks_exact(4).map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]]));
    let room = words.next().unwrap() as usize;
    Ok((room, words.collect()))
}

pub fn encode_words(w: &[u32]) -> Vec<u8> {
    let mut v = Vec::with_capacity(w.len() * 4);
    for x in w {
        v.extend_from_slice(&x.to_le_bytes());
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loopback_echoes_in_order_respecting_room() {
        let s = LinkState::with(Box::new(Loopback::default()));
        assert_eq!(s.pump(&[1, 2, 3], 2), vec![1, 2]);
        assert_eq!(s.pump(&[4], 0), Vec::<u32>::new());
        assert_eq!(s.pump(&[], 10), vec![3, 4]);
    }

    #[test]
    fn codec_roundtrip() {
        let mut body = 7u32.to_le_bytes().to_vec();
        body.extend(encode_words(&[0xDEADBEEF, 1]));
        assert_eq!(decode_request(&body).unwrap(), (7, vec![0xDEADBEEF, 1]));
        assert!(decode_request(&[1, 2]).is_err());
    }
}
