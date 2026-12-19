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
