-- Design pass 2 (d3_models.png): LOCAL/CLOUD group tabs, provider card with address and
-- local/online chips, radio + "in use" chip, offline provider collapsed, cloud teaser + SCAN.
-- MODEL_ITEM carries the optional trailing addr str8 (bridge/src/protocol/appmsg.rs).
local function u16(n) return string.char(n & 255, (n >> 8) & 255) end
local function u32(n) return u16(n & 0xFFFF) .. u16((n >> 16) & 0xFFFF) end
local function s8(s) return string.char(#s) .. s end
local function pkt(ty, payload) return {op = "cmd", cmd = "LINK_PACKET", arg0 = ty, text = payload} end
local function item(idx, total, id, flags, rt, name, detail, ep, addr)
  return pkt(0x11, u16(idx) .. u16(total) .. u16(1) .. u32(id) .. string.char(flags, rt) .. u16(0) .. s8(name) .. s8(detail) .. s8(ep) .. s8(addr))
end
local W = {op = "wait_idle"}
local function k(key) return {op = "keys", keys = {key}} end
return {
  timeout_frames = 2000,
  steps = {
    {op = "cmd", cmd = "SET_THEME", arg0 = "pocket", arg1 = "emulator"},
    {op = "cmd", cmd = "SET_CUT", arg0 = "g9"},
    {op = "cmd", cmd = "SET_LANG", arg0 = "ko"},
    {op = "cmd", cmd = "SET_SCENE", arg0 = "MODELS"},
    item(0, 7, 101, 1 + 16 + 64, 4, "Qwen2.5-Coder-3B", "3B \194\183 4bit", "oMLX :8000", "127.0.0.1:8000"),
    item(1, 7, 102, 1 + 16, 4, "Qwen3.5-9B", "9B \194\183 4bit", "oMLX :8000", "127.0.0.1:8000"),
    item(2, 7, 103, 1 + 16, 4, "gemma-4-e4b", "e4b \194\183 4bit", "oMLX :8000", "127.0.0.1:8000"),
    item(3, 7, 104, 1, 0, "(Ollama) offline", "", "Ollama :11434", "127.0.0.1:11434"),
    item(4, 7, 105, 2 + 16, 16, "claude-sonnet-4-5", "ctx 200k", "Anthropic", ""),
    item(5, 7, 106, 2 + 16, 16, "claude-haiku-4-5", "ctx 200k", "Anthropic", ""),
    item(6, 7, 107, 2 + 32, 17, "(OpenAI) add a key on desktop", "", "OpenAI", ""),
    pkt(0x12, u16(7) .. u16(1) .. string.char(0)),
    W, {op = "shot", name = "models_local"},
    k("DOWN"), W, {op = "shot", name = "models_local_sel"},
    k("R"), W, {op = "shot", name = "models_cloud"},
    {op = "cmd", cmd = "SET_LANG", arg0 = "en"},
    W, {op = "shot", name = "models_cloud_en"},
    {op = "expect", counter = "vblank_overrun", cmp = "==", value = 0},
    {op = "expect", counter = "glyphs_max", cmp = "<=", value = 20},
  },
}
