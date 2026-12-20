//! LBA-Link v1 wire constants. Mirror of rom/src/link/lba_proto.h (spec §8).
//! `tests` below and rom/link-host/test_crc.c pin the same values.

pub const KIND_NULL: u8 = 0;
pub const KIND_DATA: u8 = 1;
pub const KIND_LINK: u8 = 2;
pub const KIND_INVALID: u8 = 3;
pub const H_MORE: u8 = 0x20;
pub const H_SOP: u8 = 0x04;

pub const WORD_NULL: u32 = 0;
pub const WORD_NODEV: u32 = 0xFFFF_FFFF;

pub const LT_STATUS: u8 = 0;
pub const LT_NAK: u8 = 1;
pub const LT_PING: u8 = 2;
pub const LT_PONG: u8 = 3;
pub const LT_SYNC: u8 = 4;
/// M3 extension: sender's DATA-word count (u16 LE in P0..P1), sent twice back to back.
pub const LT_CREDIT: u8 = 5;

pub const NAK_CRC: u8 = 0;
pub const NAK_WSEQ_GAP: u8 = 1;
pub const NAK_LEN: u8 = 2;
pub const NAK_BUSY: u8 = 3;
pub const NAK_MAGIC: u8 = 4;
pub const NAK_ORDER: u8 = 5;

pub const MAGIC: u8 = 0xA5;
pub const PKT_HDR: usize = 5;
pub const PKT_OVERHEAD: usize = 7;
pub const ROM_MAX_RX_PAYLOAD: usize = 1024;
pub const ROM_MAX_TX_PAYLOAD: usize = 512;
pub const HOST_MAX_RX_PAYLOAD: usize = 4096;
pub const ROM_RX_WINDOW: u16 = 512;
pub const HOST_RX_WINDOW: u16 = 8192;
pub const MAX_UNACKED: usize = 32;
pub const DUP_RANGE: u8 = 128;

pub const CRC_INIT: u16 = 0xFFFF;
pub const CRC_CHECK: u16 = 0x29B1;

pub const T_HELLO: u8 = 0x01;
pub const T_HELLO_ACK: u8 = 0x02;
pub const T_STATE_SYNC: u8 = 0x05;
pub const T_ECHO_REQ: u8 = 0x06;
pub const T_ECHO_RSP: u8 = 0x07;
pub const T_PROTO_ERROR: u8 = 0x0F;
pub const T_CHAT_SEND: u8 = 0x24;
pub const T_CHAT_ACCEPT: u8 = 0x25;

pub const PROTO_MAJOR: u8 = 1;
pub const PROTO_MINOR: u8 = 0;
pub const HELLO_LEN_MIN: usize = 49;

pub const HOST_RTO_TICKS: u32 = 30;
pub const HOST_BUSY_TICKS: u32 = 10;
pub const HOST_NAK_HOLDOFF_TICKS: u32 = 8;
pub const HOST_LOST_MS: u64 = 2000;
pub const EMU_RX_DEPTH: usize = 128;

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn header_examples_match_spec() {
        // §8.4.2: DATA MORE WSEQ0 SOP N3 = 0x67, LINK STATUS WSEQ1 = 0x88
        assert_eq!((KIND_DATA << 6) | H_MORE | H_SOP | 3, 0x67);
        assert_eq!((KIND_LINK << 6) | (1 << 3) | LT_STATUS, 0x88);
    }
}

// M4 app-layer message types (spec §8.8.1)
pub const T_CAPS_UPDATE: u8 = 0x03;
pub const T_CAPS_ACK: u8 = 0x04;
pub const T_MODEL_LIST_REQ: u8 = 0x10;
pub const T_MODEL_ITEM: u8 = 0x11;
pub const T_MODEL_LIST_END: u8 = 0x12;
pub const T_MODEL_SELECT: u8 = 0x13;
pub const T_MODEL_SELECTED: u8 = 0x14;
pub const T_MODEL_RESCAN: u8 = 0x15;
pub const T_BLOCK_BEGIN: u8 = 0x20;
pub const T_LINE_PUT: u8 = 0x21;
pub const T_STREAM_APPEND: u8 = 0x22;
pub const T_BLOCK_END: u8 = 0x23;
pub const T_TURN_END: u8 = 0x26;
pub const T_HIST_REQ: u8 = 0x28;
pub const T_HIST_DONE: u8 = 0x29;
pub const T_CONV_RESET: u8 = 0x2E;
pub const T_FOCUS: u8 = 0x30;
pub const T_INPUT_COMMIT: u8 = 0x31;
pub const T_INPUT_COMPOSE: u8 = 0x32;
pub const T_KEY: u8 = 0x33;
pub const T_STATUS: u8 = 0x40;
pub const T_HEARTBEAT: u8 = 0x41;
pub const T_STOP: u8 = 0x48;
pub const T_ERROR: u8 = 0x70;
pub const T_TOAST: u8 = 0x72;

// M5 agent / approval / viewer (spec §8.8.1, §8.8.4–8.8.8). AGENT_CONTROL has no number in
// the §8 table (the §10.3.4 draft used 0x42, which §8 gives to CARD_UPSERT); M5 uses 0x4B.
pub const T_SETTINGS_SET: u8 = 0x18;
pub const T_RULE_LIST_REQ: u8 = 0x1A;
pub const T_RULE_ITEM: u8 = 0x1B;
pub const T_RULE_REVOKE: u8 = 0x1C;
pub const T_CONV_NEW: u8 = 0x2D;
pub const T_CARD_UPSERT: u8 = 0x42;
pub const T_CARD_PREVIEW: u8 = 0x43;
pub const T_PLAN_RESET: u8 = 0x45;
pub const T_PLAN_ITEM: u8 = 0x46;
pub const T_AGENT_CONTROL: u8 = 0x4B;
pub const T_APPROVAL_REQ: u8 = 0x50;
pub const T_APPROVAL_PART: u8 = 0x51;
pub const T_APPROVAL_DECISION: u8 = 0x52;
pub const T_APPROVAL_RESULT: u8 = 0x53;
pub const T_APPROVAL_CANCEL: u8 = 0x54;
pub const T_APPROVAL_ASK_WHY: u8 = 0x55;
pub const T_VIEW_OPEN: u8 = 0x60;
pub const T_VIEW_INFO: u8 = 0x61;
pub const T_PAGE_REQ: u8 = 0x62;
pub const T_TEXT_ROWS: u8 = 0x64;

// M6 IME + conversation list (spec §8 table; §5.10.1 payloads). KANJI_CANCEL has no number in
// the §8 table: M6 uses 0x37 (next free). CONV_* per §8.8.4.
pub const T_KANJI_QUERY: u8 = 0x34;
pub const T_KANJI_CANDIDATES: u8 = 0x35;
pub const T_KANJI_COMMIT: u8 = 0x36;
pub const T_KANJI_CANCEL: u8 = 0x37;
pub const T_CONV_LIST_REQ: u8 = 0x2A;
pub const T_CONV_ITEM: u8 = 0x2B;
pub const T_CONV_OPEN: u8 = 0x2C;
// Conversation list actions (spec §8 table, §8.8.4): free IDs next to CONV_*.
pub const T_CONV_RENAME: u8 = 0x2F;
pub const T_CONV_DELETE: u8 = 0x38;
