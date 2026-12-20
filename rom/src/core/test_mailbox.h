// LLM Boy Advance - TEST_MAILBOX: headless test injection + test counters
// (M1 contract, spec 11.6 T3, M1 criteria 3/4).
// Owner of this header: tech lead.
//   Storage + command dispatch: app/test builder (rom/test/test_mailbox.c).
//   Counter updates: whoever owns the measured code (TC_* macros below).
//
// Only TEST=1 builds (-DTEST_MAILBOX) contain the mailbox. In other builds
// every TC_* macro and test_mailbox_poll() compile to nothing.
//
// Lua side: scripts/test-golden.ps1 reads the addresses of the global symbols
// `lba_test_mailbox` and `lba_test_counters` from rom/llm-boy-advance-test.map
// and bakes them into the generated scene script. Offsets below are frozen by
// static asserts; Lua uses them as literal numbers. All fields little-endian.
// UI-level injection only: the link layer is never tested through this.

#ifndef LBA_CORE_TEST_MAILBOX_H
#define LBA_CORE_TEST_MAILBOX_H

#include <tonc_types.h>
#include "core/budget.h"

#define LBA_MB_MAGIC        0x4D41424Cu   // "LBAM" little-endian bytes 'L','B','A','M'
#define LBA_TC_MAGIC        0x4341424Cu   // "LBAC"
#define LBA_MB_VERSION      1
#define LBA_MB_PAYLOAD_MAX  1024

// ---------------------------------------------------------------------------
// Commands (Lua -> ROM). Handshake, one command in flight:
//   Lua: wait cmd == 0; write payload[0..len), arg0, arg1, len, seq (= last+1),
//        and finally cmd (all inside one frame callback).
//   ROM: test_mailbox_poll() once per frame (main loop, after key_poll):
//        if cmd != 0: execute, ack_seq = seq, status = MB_ST_*, cmd = 0.
//   Lua: next frame(s) sees cmd == 0 && ack_seq == seq -> check status.
// ---------------------------------------------------------------------------
typedef enum MbCmd {
    MB_CMD_NONE        = 0,
    MB_CMD_SET_SCENE   = 1,   // arg0 = MbScene. Resets the scene to its initial state.
    MB_CMD_LOG_CLEAR   = 2,   // chat log empty, scroll to bottom
    MB_CMD_LOG_APPEND  = 3,   // arg0 = MbRole, arg1 = MB_APPEND_*, payload = UTF-8 (len bytes, not NUL-terminated)
                              //  '\n' in payload = hard line break. Text goes through the
                              //  typewriter (glyph queue, <= GLYPHS_PER_FRAME/frame) unless MB_APPEND_INSTANT.
    MB_CMD_SET_THEME   = 4,   // arg0 = ThemeId, arg1 = GammaId (gfx/palette_roles.h)
    MB_CMD_SET_CUT     = 5,   // arg0 = body FontCutId (0 G7 compact, 1 G9 normal, 2 G11 large). Re-renders.
    MB_CMD_KEYS        = 6,   // arg0 = KEY_* mask, arg1 = hold frames (>=1). Via key_inject().
    MB_CMD_SNAPSHOT    = 7,   // ROM copies lba_test_counters into mailbox.snap, snap_seq = seq
    MB_CMD_RESET_COUNTERS = 8,// zero vblank_overrun and every *_max field (after scene setup)
    MB_CMD_SET_LANG    = 9,   // arg0 = UI lang (0 ko, 1 en, 2 ja; same as strings.h UiLang)
    MB_CMD_SET_TITLE   = 10,  // payload = UTF-8 model name/title shown in STATUS
    MB_CMD_SET_SPEED   = 11,  // arg0 = typing speed (0 natural, 1 fast, 2 instant)
    MB_CMD_TEXT_PAGE   = 12,
    MB_CMD_LINK_PACKET = 13,  // M4: payload delivered as an incoming app packet, arg0 = LBA type (no link needed)  // SCENE_TEXT_PAGE only: payload drawn on BODY, arg0 = FontCutId, arg1 = PalRole fg
    MB_CMD_PREVIEW     = 14,  // design pass 2: M5 shapes with dummy data. arg0 0 off, 1 Settings Agent toggles/Risk, 2 chat READ card + APPROVE EDIT
    MB_CMD_SOUND       = 15,  // M7: arg0 = SndId (0 = just set level), arg1 = sound level 0 off / 1 quiet / 2 normal / 3 all, | 4 BGM on, | 8 reset tick stats
    MB_CMD_BOOT_ANIM   = 16,  // M7+: boot title animation. arg0 0 static (default), 1 play from frame arg1, 2 hold frame arg1
    MB_CMD_COUNT
} MbCmd;

typedef enum MbStatus {
    MB_ST_OK          = 0,
    MB_ST_UNKNOWN_CMD = 1,
    MB_ST_BAD_ARG     = 2,
    MB_ST_FULL        = 3,    // log/glyph queue full, retry later
    MB_ST_WRONG_SCENE = 4
} MbStatus;

typedef enum MbScene {
    SCENE_NONE      = 0,
    SCENE_BOOT      = 1,      // spec 4.1, static checklist (no link)
    SCENE_CHAT      = 2,      // spec 4.3, log from MB_CMD_LOG_APPEND
    SCENE_SETTINGS  = 3,      // spec 4.13
    SCENE_TEXT_PAGE = 4,      // test-only glyph sheet: STATUS + BODY text, no chrome logic
    SCENE_LINK_TEST = 5,      // M3 Settings > Link test (ECHO); not reachable via MB_CMD_SET_SCENE checks
    SCENE_MODELS    = 6,      // M4 model select (§4.2)
    SCENE_COUNT
} MbScene;

typedef enum MbRole {
    MB_ROLE_USER   = 0,       // gutter amber '›', ink-hi
    MB_ROLE_MODEL  = 1,       // ink
    MB_ROLE_SYSTEM = 2,       // ink-dim
    MB_ROLE_CODE   = 3        // code block (mono cut, paper-2 band)
} MbRole;

#define MB_APPEND_LINE_END   0x01u   // text ends a line (like STREAM_APPEND line_complete)
#define MB_APPEND_NEW_TURN   0x02u   // start a new turn (4px gap) before this text
#define MB_APPEND_INSTANT    0x04u   // bypass typewriter: rasterize immediately (still shadow-only)

// ---------------------------------------------------------------------------
// Counters (ROM -> Lua). Separate global symbol `lba_test_counters`.
// ---------------------------------------------------------------------------
typedef struct LbaTestCounters {
    u32 magic;              // 0x00 LBA_TC_MAGIC
    u32 frame;              // 0x04 copy of g_frame (VBlank ISR)
    u32 vblank_overrun;     // 0x08 commits that started or ended with VCOUNT outside [160,227]
    u32 commit_count;       // 0x0C gfx_vblank_commit calls
    u16 oam_used;           // 0x10 g_oam_used at last commit
    u16 oam_used_max;       // 0x12
    u32 vram_bg_bytes;      // 0x14 BG VRAM bytes in use by the layout (tiles + maps)
    u32 vram_obj_bytes;     // 0x18 OBJ VRAM bytes uploaded (highest tile used + 1) * 32
    u32 dma_bytes_last;     // 0x1C VRAM+OAM+PAL bytes copied by the last commit
    u32 dma_bytes_max;      // 0x20
    u16 glyphs_last;        // 0x24 glyphs rasterized by the last render_step
    u16 glyphs_max;         // 0x26 must stay <= GLYPHS_PER_FRAME
    u16 glyphs_pending;     // 0x28 textq_pending() after the last render_step
    u16 dirty_pending;      // 0x2A canvas tiles still dirty after the last commit
    u16 commit_vcount_start;// 0x2C REG_VCOUNT at the start of the last commit
    u16 commit_vcount_end;  // 0x2E REG_VCOUNT at the end of the last commit
    u32 scene;              // 0x30 current MbScene
    u32 busy;               // 0x34 nonzero while a scene/cut/theme change is still animating
    u32 reserved[2];        // 0x38 M7: [0] sound last id | played << 16, [1] sounds suppressed | sound_tick max cycles << 16
} LbaTestCounters;          // 0x40 bytes

LBA_ASSERT_OFFSET(LbaTestCounters, magic,               0x00);
LBA_ASSERT_OFFSET(LbaTestCounters, frame,               0x04);
LBA_ASSERT_OFFSET(LbaTestCounters, vblank_overrun,      0x08);
LBA_ASSERT_OFFSET(LbaTestCounters, commit_count,        0x0C);
LBA_ASSERT_OFFSET(LbaTestCounters, oam_used,            0x10);
LBA_ASSERT_OFFSET(LbaTestCounters, oam_used_max,        0x12);
LBA_ASSERT_OFFSET(LbaTestCounters, vram_bg_bytes,       0x14);
LBA_ASSERT_OFFSET(LbaTestCounters, vram_obj_bytes,      0x18);
LBA_ASSERT_OFFSET(LbaTestCounters, dma_bytes_last,      0x1C);
LBA_ASSERT_OFFSET(LbaTestCounters, dma_bytes_max,       0x20);
LBA_ASSERT_OFFSET(LbaTestCounters, glyphs_last,         0x24);
LBA_ASSERT_OFFSET(LbaTestCounters, glyphs_max,          0x26);
LBA_ASSERT_OFFSET(LbaTestCounters, glyphs_pending,      0x28);
LBA_ASSERT_OFFSET(LbaTestCounters, dirty_pending,       0x2A);
LBA_ASSERT_OFFSET(LbaTestCounters, commit_vcount_start, 0x2C);
LBA_ASSERT_OFFSET(LbaTestCounters, commit_vcount_end,   0x2E);
LBA_ASSERT_OFFSET(LbaTestCounters, scene,               0x30);
LBA_ASSERT_OFFSET(LbaTestCounters, busy,                0x34);
LBA_ASSERT_SIZE(LbaTestCounters, 0x40);

// ---------------------------------------------------------------------------
// Mailbox (Lua <-> ROM). Global symbol `lba_test_mailbox` in EWRAM.
// ---------------------------------------------------------------------------
typedef struct LbaTestMailbox {
    u32 magic;              // 0x00 LBA_MB_MAGIC, written by ROM last in test_mailbox_init()
    u16 version;            // 0x04 LBA_MB_VERSION
    u16 size;               // 0x06 sizeof(LbaTestMailbox)
    u8  ready;              // 0x08 1 once the main loop runs (Lua waits for magic && ready)
    u8  cmd;                // 0x09 MbCmd; Lua writes LAST, ROM clears to 0 when done
    u8  status;             // 0x0A MbStatus of the last completed command
    u8  pad0;               // 0x0B
    u16 seq;                // 0x0C Lua: sequence of the command in `cmd`
    u16 ack_seq;            // 0x0E ROM: sequence of the last completed command
    u32 arg0;               // 0x10
    u32 arg1;               // 0x14
    u16 len;                // 0x18 payload length (<= LBA_MB_PAYLOAD_MAX)
    u16 snap_seq;           // 0x1A ROM: seq of the command that filled `snap`
    u32 reserved[1];        // 0x1C
    LbaTestCounters snap;   // 0x20 snapshot written by MB_CMD_SNAPSHOT
    u8  payload[LBA_MB_PAYLOAD_MAX]; // 0x60
} LbaTestMailbox;           // 0x460 bytes

LBA_ASSERT_OFFSET(LbaTestMailbox, magic,    0x00);
LBA_ASSERT_OFFSET(LbaTestMailbox, version,  0x04);
LBA_ASSERT_OFFSET(LbaTestMailbox, size,     0x06);
LBA_ASSERT_OFFSET(LbaTestMailbox, ready,    0x08);
LBA_ASSERT_OFFSET(LbaTestMailbox, cmd,      0x09);
LBA_ASSERT_OFFSET(LbaTestMailbox, status,   0x0A);
LBA_ASSERT_OFFSET(LbaTestMailbox, seq,      0x0C);
LBA_ASSERT_OFFSET(LbaTestMailbox, ack_seq,  0x0E);
LBA_ASSERT_OFFSET(LbaTestMailbox, arg0,     0x10);
LBA_ASSERT_OFFSET(LbaTestMailbox, arg1,     0x14);
LBA_ASSERT_OFFSET(LbaTestMailbox, len,      0x18);
LBA_ASSERT_OFFSET(LbaTestMailbox, snap_seq, 0x1A);
LBA_ASSERT_OFFSET(LbaTestMailbox, snap,     0x20);
LBA_ASSERT_OFFSET(LbaTestMailbox, payload,  0x60);
LBA_ASSERT_SIZE(LbaTestMailbox, 0x460);

#ifdef TEST_MAILBOX

// Defined in rom/test/test_mailbox.c with EWRAM_BSS (not zeroed by crt0:
// test_mailbox_init() must clear both, then write magic last).
extern volatile LbaTestMailbox  lba_test_mailbox;
extern volatile LbaTestCounters lba_test_counters;

void test_mailbox_init(void);   // main(), after gfx_init()
void test_mailbox_poll(void);   // main loop, once per frame, after key_poll()

#define TC_SET(field, v)  (lba_test_counters.field = (v))
#define TC_ADD(field, v)  (lba_test_counters.field += (v))
#define TC_INC(field)     (lba_test_counters.field++)
#define TC_MAX(field, v)  do { u32 tc_v_ = (u32)(v); \
                               if (tc_v_ > lba_test_counters.field) lba_test_counters.field = tc_v_; } while (0)

#else

static inline void test_mailbox_init(void) {}
static inline void test_mailbox_poll(void) {}
#define TC_SET(field, v)  ((void)0)
#define TC_ADD(field, v)  ((void)0)
#define TC_INC(field)     ((void)0)
#define TC_MAX(field, v)  ((void)0)

#endif // TEST_MAILBOX

#endif // LBA_CORE_TEST_MAILBOX_H
