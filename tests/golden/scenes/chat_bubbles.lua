-- Design pass 2 (d3_chat.png): user bubble (sky, blue border, right) + person avatar, model
-- panel (face, bevel border) + robot avatar, code band inside the panel, system line, a
-- two-line user bubble; then the M5 shapes via MB_CMD_PREVIEW 2 (READ tool card in the log and
-- the APPROVE EDIT box with dummy data, test only).
local W = {op = "wait_idle"}
return {
  timeout_frames = 2000,
  steps = {
    {op = "cmd", cmd = "SET_THEME", arg0 = "pocket", arg1 = "emulator"},
    {op = "cmd", cmd = "SET_CUT", arg0 = "g9"},
    {op = "cmd", cmd = "SET_LANG", arg0 = "ko"},
    {op = "cmd", cmd = "SET_SCENE", arg0 = "CHAT"},
    {op = "cmd", cmd = "SET_TITLE", text = "qwen2.5-coder:7b"},
    {op = "cmd", cmd = "LOG_CLEAR"},
    W, {op = "cmd", cmd = "RESET_COUNTERS"},
    {op = "append", role = "system", text = "connected · qwen2.5-coder:7b · oMLX", flags = {"line_end", "new_turn", "instant"}},
    {op = "append", role = "user", text = "main.rs 읽고 parse() 좀 빠르게 고쳐줘", flags = {"line_end", "new_turn", "instant"}},
    {op = "append", role = "model", text = "parse()가 줄마다 Vec를 새로 할당해요. Reuse one buffer — 直します。", flags = {"line_end", "new_turn", "instant"}},
    {op = "append", role = "code", text = "buf.clear(); parse_into(line, &mut buf);", flags = {"line_end", "instant"}},
    {op = "append", role = "user", text = "좋아, 그렇게 해줘. テストも追加して、全部まとめて一回でお願い。", flags = {"line_end", "new_turn", "instant"}},
    W, {op = "frames", n = 2},
    {op = "shot", name = "chat_bubbles"},
    {op = "cmd", cmd = "LOG_CLEAR"},
    {op = "append", role = "user", text = "main.rs 읽고 parse() 좀 빠르게 고쳐줘", flags = {"line_end", "new_turn", "instant"}},
    {op = "append", role = "model", text = "", flags = {"new_turn", "instant"}},
    {op = "cmd", cmd = "PREVIEW", arg0 = 2},
    {op = "append", role = "model", text = "parse()가 줄마다 Vec를 새로 할당해요. Reuse one buffer — 直します。", flags = {"line_end", "instant"}},
    W, {op = "frames", n = 2},
    {op = "shot", name = "chat_m5_preview"},
    {op = "expect", counter = "vblank_overrun", cmp = "==", value = 0},
    {op = "expect", counter = "glyphs_max", cmp = "<=", value = 20},
  },
}
