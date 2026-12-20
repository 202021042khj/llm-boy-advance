// LLM Boy Advance - LBA-Link v1 wire constants (spec §8). Shared by the ROM build
// and the host-compiled link simulator (rom/link-host). The Rust mirror is
// bridge/src/protocol/consts.rs; tests on both sides check the same values.
//
// Wire layout of a u32 word: bits 31..24 header H, 23..16 P0, 15..8 P1, 7..0 P2.
// Only byte-level serialisation is shared, never struct packing.
#ifndef LBA_LINK_PROTO_H
#define LBA_LINK_PROTO_H

// ---- word layer (§8.4) ----------------------------------------------------
#define LBA_KIND_NULL        0u
#define LBA_KIND_DATA        1u
#define LBA_KIND_LINK        2u
#define LBA_KIND_INVALID     3u

#define LBA_H_KIND(h)        (((h) >> 6) & 3u)
#define LBA_H_MORE           0x20u
#define LBA_H_WSEQ(h)        (((h) >> 3) & 3u)
#define LBA_H_SOP            0x04u
#define LBA_H_N(h)           ((h) & 3u)
#define LBA_H_LTYPE(h)       ((h) & 7u)

#define LBA_WORD_NULL        0x00000000u
#define LBA_WORD_NODEV       0xFFFFFFFFu

// LINK types (header bits 2..0)
#define LBA_LT_STATUS        0u   // P0 ack, P1..P2 limit u16 LE (P1 = lo, P2 = hi)
#define LBA_LT_NAK           1u   // P0 expect, P1 reason, P2 0
#define LBA_LT_PING          2u   // P0 nonce lo, P1 nonce hi (R->H)
#define LBA_LT_PONG          3u   // P0 nonce lo, P1 nonce hi, P2 host state (H->R)
#define LBA_LT_SYNC          4u   // P0 nonce lo, P1 nonce hi, P2 phase
#define LBA_LT_CREDIT        5u   // M3 extension: P0..P1 sender DATA-word count u16 LE (sent twice, back to back)

#define LBA_NAK_CRC          0u
#define LBA_NAK_WSEQ_GAP     1u
#define LBA_NAK_LEN          2u
#define LBA_NAK_BUSY         3u
#define LBA_NAK_MAGIC        4u
#define LBA_NAK_ORDER        5u   // M3: out-of-order SEQ (spec lists only 0..4; 5 is informative)

// ---- packet layer (§8.5) --------------------------------------------------
#define LBA_MAGIC            0xA5u
#define LBA_PKT_HDR          5u    // MAGIC TYPE SEQ LEN(2)
#define LBA_PKT_OVERHEAD     7u    // + CRC16
#define LBA_ROM_MAX_RX_PAYLOAD 1024u
#define LBA_ROM_MAX_TX_PAYLOAD 512u
#define LBA_HOST_MAX_RX_PAYLOAD 4096u
#define LBA_ROM_RX_WINDOW    512u  // DATA words (credit window H->R)
#define LBA_HOST_RX_WINDOW   8192u // DATA words (credit window R->H)
#define LBA_MAX_UNACKED      32u   // packets per direction
#define LBA_DUP_RANGE        128u  // serial distance treated as duplicate

#define LBA_CRC_INIT         0xFFFFu
#define LBA_CRC_CHECK        0x29B1u   // CRC-16/CCITT-FALSE("123456789")

// message types used in M3 (§8.8.1)
#define LBA_T_HELLO          0x01u
#define LBA_T_HELLO_ACK      0x02u
#define LBA_T_STATE_SYNC     0x05u
#define LBA_T_ECHO_REQ       0x06u
#define LBA_T_ECHO_RSP       0x07u
#define LBA_T_PROTO_ERROR    0x0Fu
#define LBA_T_CHAT_SEND      0x24u
#define LBA_T_CHAT_ACCEPT    0x25u
// M4 app layer (§8.8.1)
#define LBA_T_CAPS_UPDATE    0x03u
#define LBA_T_CAPS_ACK       0x04u
#define LBA_T_MODEL_LIST_REQ 0x10u
#define LBA_T_MODEL_ITEM     0x11u
#define LBA_T_MODEL_LIST_END 0x12u
#define LBA_T_MODEL_SELECT   0x13u
#define LBA_T_MODEL_SELECTED 0x14u
#define LBA_T_MODEL_RESCAN   0x15u
#define LBA_T_BLOCK_BEGIN    0x20u
#define LBA_T_LINE_PUT       0x21u
#define LBA_T_STREAM_APPEND  0x22u
#define LBA_T_BLOCK_END      0x23u
#define LBA_T_TURN_END       0x26u
#define LBA_T_HIST_REQ       0x28u
#define LBA_T_HIST_DONE      0x29u
#define LBA_T_CONV_RESET     0x2Eu
#define LBA_T_FOCUS          0x30u
#define LBA_T_INPUT_COMMIT   0x31u
#define LBA_T_INPUT_COMPOSE  0x32u
#define LBA_T_KEY            0x33u
#define LBA_T_STATUS         0x40u
#define LBA_T_HEARTBEAT      0x41u
#define LBA_T_STOP           0x48u
// M5 agent / approval (spec §8 message table; AGENT_CONTROL moved to 0x4B, see docs/m5)
#define LBA_T_SETTINGS_SET   0x18u
#define LBA_T_RULE_LIST_REQ  0x1Au
#define LBA_T_RULE_ITEM      0x1Bu
#define LBA_T_RULE_REVOKE    0x1Cu
#define LBA_T_CONV_NEW       0x2Du
#define LBA_T_CARD_UPSERT    0x42u
#define LBA_T_CARD_PREVIEW   0x43u
#define LBA_T_PLAN_RESET     0x45u
#define LBA_T_PLAN_ITEM      0x46u
#define LBA_T_AGENT_CONTROL  0x4Bu
#define LBA_T_APPROVAL_REQ   0x50u
#define LBA_T_APPROVAL_PART  0x51u
#define LBA_T_APPROVAL_DECISION 0x52u
#define LBA_T_APPROVAL_RESULT 0x53u
#define LBA_T_APPROVAL_CANCEL 0x54u
#define LBA_T_APPROVAL_ASK_WHY 0x55u
#define LBA_T_VIEW_OPEN      0x60u
#define LBA_T_VIEW_INFO      0x61u
#define LBA_T_PAGE_REQ       0x62u
#define LBA_T_TEXT_ROWS      0x64u
// M6 IME + conversation list (KANJI_CANCEL 0x37: not in the §8 table, see docs/m6)
#define LBA_T_CONV_LIST_REQ  0x2Au
#define LBA_T_CONV_ITEM      0x2Bu
#define LBA_T_CONV_OPEN      0x2Cu
#define LBA_T_CONV_RENAME    0x2Fu   // list actions (spec §8 table, §8.8.4)
#define LBA_T_CONV_DELETE    0x38u
#define LBA_T_KANJI_QUERY    0x34u
#define LBA_T_KANJI_CANDIDATES 0x35u
#define LBA_T_KANJI_COMMIT   0x36u
#define LBA_T_KANJI_CANCEL   0x37u
#define LBA_T_ERROR          0x70u
#define LBA_T_TOAST          0x72u

#define LBA_PROTO_MAJOR      1u
#define LBA_PROTO_MINOR      0u
#define LBA_HELLO_LEN_MIN    49u   // fixed fields 0..47 + str8 len byte

// ---- timing (§8.3.5, §8.3.8). ROM units: frames unless noted --------------
#define LBA_POLL_MIN         4u
#define LBA_BURST_MAX_256K   64u
#define LBA_BURST_MAX_2M     192u
#define LBA_SI_RETRY_MAX     16u
#define LBA_T_WORD_WD        2u
#define LBA_T_SI_PROBE       60u
#define LBA_T_NODEV_WORDS    8u
#define LBA_T_HELLO_RETRY    30u
#define LBA_T_RTO            20u
#define LBA_RTO_RESYNC       5u
#define LBA_T_SYNC           60u
#define LBA_SYNC_TRIES       3u
#define LBA_T_PING           60u
#define LBA_T_SILENT         300u
#define LBA_NODEV_PROBE_EVERY 15u
#define LBA_NAK_HOLDOFF      8u    // M3: same-expect NAK suppression window
#define LBA_T_ECHO           300u

// Host side units: ticks (= ROM STATUS words received)
#define LBA_HOST_RTO_TICKS   30u
#define LBA_HOST_BUSY_TICKS  10u
#define LBA_HOST_LOST_MS     2000u
#define LBA_EMU_RX_DEPTH     128u  // JS keeps the llm-sio RX ring at most this deep

// ---- link states (§8.6.1) -------------------------------------------------
#define LBA_ST_DISABLED      0u
#define LBA_ST_NO_DEVICE     1u
#define LBA_ST_HELLO_WAIT    2u
#define LBA_ST_SESSION       3u
#define LBA_ST_RESYNC        4u

// ---- SIO registers (§8.3.1) -----------------------------------------------
#define LBA_SIOCNT_256K      0x5001u
#define LBA_SIOCNT_2M        0x5003u
#define LBA_SIOCNT_START     0x0080u
#define LBA_SIOCNT_SI        0x0004u
#define LBA_RCNT_NORMAL      0x0000u

#endif // LBA_LINK_PROTO_H
