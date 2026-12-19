-- M4 OSK goldens: 4 layers (EN / 한 / かな / 123) x shift (off / on). Chat scene, A opens
-- the OSK, L cycles shift (off -> one-shot -> lock -> off), SELECT = next layer.
local function shot(name) return {op = "shot", name = name} end
local W = {op = "wait_idle"}
return {
  timeout_frames = 3000,
  steps = {
    {op = "cmd", cmd = "SET_THEME", arg0 = "pocket", arg1 = "emulator"},
    {op = "cmd", cmd = "SET_CUT", arg0 = "g9"},
    {op = "cmd", cmd = "SET_LANG", arg0 = "en"},
    {op = "cmd", cmd = "SET_SCENE", arg0 = "CHAT"},
    {op = "cmd", cmd = "SET_TITLE", text = "Qwen2.5-Coder-3B"},
    {op = "cmd", cmd = "LOG_CLEAR"},
    {op = "append", role = "user", text = "OSK test", flags = {"line_end", "new_turn", "instant"}},
    W,
    {op = "keys", keys = {"A"}}, {op = "frames", n = 4}, W, shot("osk_en"),
    {op = "keys", keys = {"L"}}, {op = "frames", n = 4}, W, shot("osk_en_shift"),
    {op = "keys", keys = {"L"}}, {op = "frames", n = 4}, {op = "keys", keys = {"L"}}, {op = "frames", n = 4},
    {op = "keys", keys = {"SELECT"}}, {op = "frames", n = 4}, W, shot("osk_ko"),
    {op = "keys", keys = {"L"}}, {op = "frames", n = 4}, W, shot("osk_ko_shift"),
    {op = "keys", keys = {"L"}}, {op = "frames", n = 4}, {op = "keys", keys = {"L"}}, {op = "frames", n = 4},
    {op = "keys", keys = {"SELECT"}}, {op = "frames", n = 4}, W, shot("osk_kana"),
    {op = "keys", keys = {"L"}}, {op = "frames", n = 4}, W, shot("osk_kana_shift"),
    {op = "keys", keys = {"L"}}, {op = "frames", n = 4}, {op = "keys", keys = {"L"}}, {op = "frames", n = 4},
    {op = "keys", keys = {"SELECT"}}, {op = "frames", n = 4}, W, shot("osk_num"),
    {op = "keys", keys = {"L"}}, {op = "frames", n = 4}, W, shot("osk_num_shift"),
    {op = "expect", counter = "vblank_overrun", cmp = "==", value = 0},
    {op = "expect", counter = "glyphs_max", cmp = "<=", value = 20},
  },
}
