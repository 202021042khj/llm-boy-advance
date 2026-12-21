-- Offline model on the GBA (rom/src/llm, stories260K): no link. Models lists the on-GBA
-- row first in LOCAL; A selects it, the prompt arrives as an INPUT_COMMIT (stands in for
-- typing on the OSK), START sends, and the story is generated in the ROM.
local function pkt(ty, payload) return {op = "cmd", cmd = "LINK_PACKET", arg0 = ty, text = payload} end
local function commit(s) return pkt(0x31, string.char(0, 0, 0, 0, 0, #s) .. s) end
local W = {op = "wait_idle"}
local function k(key) return {op = "keys", keys = {key}} end
return {
  timeout_frames = 4000,
  steps = {
    {op = "cmd", cmd = "SET_THEME", arg0 = "pocket", arg1 = "emulator"},
    {op = "cmd", cmd = "SET_CUT", arg0 = "g9"},
    {op = "cmd", cmd = "SET_LANG", arg0 = "en"},
    {op = "cmd", cmd = "SET_SCENE", arg0 = "MODELS"},
    W, {op = "shot", name = "tl_models"},
    k("A"), W,
    commit("Tom had a dog"), W,
    k("START"),
    {op = "frames", n = 600}, {op = "shot", name = "tl_story_10s"},
    {op = "frames", n = 1800}, {op = "shot", name = "tl_story_40s"},
  },
}
