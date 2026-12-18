-- Chat with mixed ko/en/ja lines across user/model/system roles (instant).
return {
  timeout_frames = 1500,
  steps = {
    {op = "cmd", cmd = "SET_THEME", arg0 = "graphite", arg1 = "emulator"},
    {op = "cmd", cmd = "SET_CUT", arg0 = "g9"},
    {op = "cmd", cmd = "SET_LANG", arg0 = "en"},
    {op = "cmd", cmd = "SET_SCENE", arg0 = "CHAT"},
    {op = "cmd", cmd = "SET_TITLE", text = "qwen2.5-coder:7b"},
    {op = "cmd", cmd = "LOG_CLEAR"},
    {op = "wait_idle"},
    {op = "frames", n = 2},
    {op = "cmd", cmd = "RESET_COUNTERS"},
    {op = "append", role = "system", text = "connected · qwen2.5-coder:7b · ollama", flags = {"line_end", "new_turn", "instant"}},
    {op = "append", role = "user",   text = "この関数、なんでこんなに遅いの？", flags = {"line_end", "new_turn", "instant"}},
    {op = "append", role = "model",  text = "parse()가 루프마다 Vec을 새로 만들어서 느려. Reuse one buffer instead.", flags = {"line_end", "new_turn", "instant"}},
    {op = "append", role = "user",   text = "OK, 고마워! ありがとう。", flags = {"line_end", "new_turn", "instant"}},
    {op = "wait_idle"},
    {op = "frames", n = 2},
    {op = "shot", name = "chat_mixed_graphite"},
    {op = "expect", counter = "vblank_overrun", cmp = "==", value = 0},
    {op = "expect", counter = "glyphs_max",     cmp = "<=", value = 20},
  },
}
