//! Message payloads used in M3 (spec §8.8.2, §8.8.4). Hand-written LE codecs.

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Hello {
    pub proto_major: u8,
    pub proto_minor: u8,
    pub epoch: u16,
    pub rom_build: u32,
    pub console: u8,
    pub link_flags: u8,
    pub max_rx_payload: u16,
    pub rx_window_words: u16,
    pub text_px: u16,
    pub font_id: u8,
    pub ui_lang: u8,
    pub resume_session: u32,
    pub last_conv_id: u16,
    pub last_msg_id: u16,
    pub rom_name: String,
}

fn u16le(b: &[u8], o: usize) -> u16 {
    u16::from_le_bytes([b[o], b[o + 1]])
}
fn u32le(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]])
}

impl Hello {
    pub fn decode(b: &[u8]) -> Option<Self> {
        if b.len() < super::consts::HELLO_LEN_MIN {
            return None;
        }
        let n = b[48] as usize;
        let name = b.get(49..49 + n)?;
        Some(Self {
            proto_major: b[0],
            proto_minor: b[1],
            epoch: u16le(b, 2),
            rom_build: u32le(b, 4),
            console: b[8],
            link_flags: b[9],
            max_rx_payload: u16le(b, 10),
            rx_window_words: u16le(b, 12),
            text_px: u16le(b, 14),
            font_id: b[25],
            ui_lang: b[34],
            resume_session: u32le(b, 40),
            last_conv_id: u16le(b, 44),
            last_msg_id: u16le(b, 46),
            rom_name: String::from_utf8_lossy(name).into_owned(),
        })
    }
    /// Test helper: a HELLO with the display fields zeroed.
    pub fn encode(&self) -> Vec<u8> {
        let mut b = vec![0u8; 48];
        b[0] = self.proto_major;
        b[1] = self.proto_minor;
        b[2..4].copy_from_slice(&self.epoch.to_le_bytes());
        b[4..8].copy_from_slice(&self.rom_build.to_le_bytes());
        b[8] = self.console;
        b[9] = self.link_flags;
        b[10..12].copy_from_slice(&self.max_rx_payload.to_le_bytes());
        b[12..14].copy_from_slice(&self.rx_window_words.to_le_bytes());
        b[14..16].copy_from_slice(&self.text_px.to_le_bytes());
        b[25] = self.font_id;
        b[34] = self.ui_lang;
        b[40..44].copy_from_slice(&self.resume_session.to_le_bytes());
        b[44..46].copy_from_slice(&self.last_conv_id.to_le_bytes());
        b[46..48].copy_from_slice(&self.last_msg_id.to_le_bytes());
        b.push(self.rom_name.len() as u8);
        b.extend_from_slice(self.rom_name.as_bytes());
        b
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HelloAck {
    pub proto_ok: u8,
    pub proto_minor: u8,
    pub epoch_echo: u16,
    pub host_session: u32,
    pub resume_result: u8,
    pub bridge_flags: u8,
    pub max_rx_payload: u16,
    pub host_window_words: u16,
    pub bridge_name: String,
    pub model_short: String,
}

impl HelloAck {
    pub fn encode(&self) -> Vec<u8> {
        let mut b = vec![0u8; 22];
        b[0] = self.proto_ok;
        b[1] = self.proto_minor;
        b[2..4].copy_from_slice(&self.epoch_echo.to_le_bytes());
        b[4..8].copy_from_slice(&self.host_session.to_le_bytes());
        b[8] = self.resume_result;
        b[9] = self.bridge_flags;
        b[10..12].copy_from_slice(&self.max_rx_payload.to_le_bytes());
        b[12..14].copy_from_slice(&self.host_window_words.to_le_bytes());
        for s in [&self.bridge_name, &self.model_short] {
            let s = &s.as_bytes()[..s.len().min(255)];
            b.push(s.len() as u8);
            b.extend_from_slice(s);
        }
        b
    }
    pub fn decode(b: &[u8]) -> Option<Self> {
        if b.len() < 24 {
            return None;
        }
        let n1 = b[22] as usize;
        let s1 = b.get(23..23 + n1)?;
        let n2 = *b.get(23 + n1)? as usize;
        let s2 = b.get(24 + n1..24 + n1 + n2)?;
        Some(Self {
            proto_ok: b[0],
            proto_minor: b[1],
            epoch_echo: u16le(b, 2),
            host_session: u32le(b, 4),
            resume_result: b[8],
            bridge_flags: b[9],
            max_rx_payload: u16le(b, 10),
            host_window_words: u16le(b, 12),
            bridge_name: String::from_utf8_lossy(s1).into_owned(),
            model_short: String::from_utf8_lossy(s2).into_owned(),
        })
    }
}

/// 0x05 STATE_SYNC (only the fields M3 uses are meaningful; the rest are zero).
pub fn state_sync(last_msg_id_accepted: u16, flags: u8) -> Vec<u8> {
    let mut b = vec![0u8; 13];
    b[5..7].copy_from_slice(&last_msg_id_accepted.to_le_bytes());
    b[9] = flags;
    b.push(0); // str8 note ""
    b
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatSend {
    pub msg_id: u16,
    pub conv_id: u16,
    pub part: u8,
    pub flags: u8,
    pub text: Vec<u8>,
}

impl ChatSend {
    pub fn decode(b: &[u8]) -> Option<Self> {
        if b.len() < 6 {
            return None;
        }
        let flags = b[5];
        let off = if flags & 0x10 != 0 { 8 } else { 6 };
        Some(Self { msg_id: u16le(b, 0), conv_id: u16le(b, 2), part: b[4], flags, text: b.get(off..)?.to_vec() })
    }
}

pub fn chat_accept(msg_id: u16, status: u8, turn_id: u16, user_block_id: u16) -> Vec<u8> {
    let mut b = Vec::with_capacity(7);
    b.extend_from_slice(&msg_id.to_le_bytes());
    b.push(status);
    b.extend_from_slice(&turn_id.to_le_bytes());
    b.extend_from_slice(&user_block_id.to_le_bytes());
    b
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hello_roundtrip() {
        let h = Hello { proto_major: 1, epoch: 0x3C71, resume_session: 9, last_msg_id: 42, rom_name: "LBA 0.1.0".into(), ..Default::default() };
        assert_eq!(Hello::decode(&h.encode()), Some(h));
    }
    #[test]
    fn hello_ack_roundtrip() {
        let a = HelloAck { proto_ok: 1, proto_minor: 0, epoch_echo: 5, host_session: 7, resume_result: 1, bridge_flags: 0x40, max_rx_payload: 4096, host_window_words: 8192, bridge_name: "x".into(), model_short: "m".into() };
        assert_eq!(HelloAck::decode(&a.encode()), Some(a));
    }
}
