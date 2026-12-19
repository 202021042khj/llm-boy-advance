-- M4 streaming over injected LBA-Link app packets (MB_CMD_LINK_PACKET): model list,
-- user block, BLOCK_BEGIN / STREAM_APPEND chunks / BLOCK_END(stopped) / TURN_END(stopped),
-- STATUS chip. Payloads are the same layouts bridge/src/protocol/appmsg.rs encodes.
local function u16(n) return string.char(n & 255, (n >> 8) & 255) end
local function u32(n) return u16(n & 0xFFFF) .. u16((n >> 16) & 0xFFFF) end
local function s8(s) return string.char(#s) .. s end
local function pkt(ty, payload) return {op = "cmd", cmd = "LINK_PACKET", arg0 = ty, text = payload} end
local function item(idx, total, id, flags, rt, name, detail, ep)
  return pkt(0x11, u16(idx) .. u16(total) .. u16(1) .. u32(id) .. string.char(flags, rt) .. u16(32) .. s8(name) .. s8(detail) .. s8(ep))
end
local function append(line, off, fl, text) return pkt(0x22, u16(1) .. u16(2) .. u16(line) .. string.char(off, fl, 0) .. s8(text)) end
local W = {op = "wait_idle"}
return {
  timeout_frames = 3000,
  steps = {
    {op = "cmd", cmd = "SET_THEME", arg0 = "pocket", arg1 = "emulator"},
    {op = "cmd", cmd = "SET_CUT", arg0 = "g9"},
    {op = "cmd", cmd = "SET_LANG", arg0 = "en"},
    {op = "cmd", cmd = "SET_SCENE", arg0 = "MODELS"},
    {op = "cmd", cmd = "LOG_CLEAR"},
    item(0, 4, 101, 1 + 16 + 64, 4, "Qwen2.5-Coder-3B-4bit", "mlx", "oMLX"),
    item(1, 4, 102, 1 + 16, 4, "gemma-4-e4b-it-4bit", "mlx", "oMLX"),
    item(2, 4, 103, 1 + 16, 0, "llama3.2:3b", "q4", "ollama"),
    item(3, 4, 104, 2 + 32, 16, "Claude (add a key on desktop)", "", "anthropic"),
    pkt(0x12, u16(4) .. u16(1) .. string.char(0)),
    W, {op = "shot", name = "m4_models"},
    pkt(0x14, string.char(0) .. u32(101) .. string.char(0) .. s8("Qwen2.5-Coder-3B")),
    W,
    {op = "expect", counter = "scene", cmp = "==", value = 2},
    {op = "cmd", cmd = "SET_SPEED", arg0 = "instant"},
    -- user block (from history, not our echo) + model stream
    pkt(0x20, u16(1) .. u16(1) .. u16(1) .. string.char(0, 0) .. u16(0)),
    pkt(0x21, u16(1) .. u16(1) .. u16(0) .. string.char(1, 0, 0, 0) .. s8("한국어로 짧게 인사해줘 / say hi")),
    pkt(0x23, u16(1) .. u16(1) .. u16(1) .. string.char(0)),
    pkt(0x40, u16(1) .. string.char(2) .. u16(1) .. string.char(0, 0) .. u16(0) .. string.char(0, 0) .. s8("")),
    W, {op = "shot", name = "m4_thinking"},
    pkt(0x20, u16(1) .. u16(2) .. u16(1) .. string.char(1, 2) .. u16(0)),
    append(0, 0, 0, "안녕하세요! 무엇을 도와드릴까요? "),
    append(0, 47, 1, "Hello"),
    append(1, 0, 0, "こんにちは、今日は"),
    pkt(0x40, u16(1) .. string.char(3) .. u16(2) .. string.char(0, 0) .. u16(187) .. string.char(0, 0) .. s8("")),
    W, {op = "shot", name = "m4_streaming"},
    pkt(0x23, u16(1) .. u16(2) .. u16(2) .. string.char(1)),
    pkt(0x26, u16(1) .. string.char(2) .. u32(12) .. string.char(3, 1) .. u16(2)),
    pkt(0x40, u16(1) .. string.char(0) .. u16(2) .. string.char(0, 0) .. u16(0) .. string.char(0, 0) .. s8("")),
    W, {op = "shot", name = "m4_stopped"},
    {op = "expect", counter = "vblank_overrun", cmp = "==", value = 0},
    {op = "expect", counter = "glyphs_max", cmp = "<=", value = 20},
  },
}
