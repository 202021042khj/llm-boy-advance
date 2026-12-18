-- STREAM_APPEND-style typewriter: natural speed (3 glyphs/frame) via queued
-- LOG_APPEND chunks. Mid-stream shots are deliberately NOT idle (fixed frame
-- counts after the append ack); final shot after wait_idle.
return {
  timeout_frames = 1800,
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
    {op = "cmd", cmd = "SET_SPEED", arg0 = "natural"},
    {op = "append", role = "user", text = "스트리밍 테스트 / streaming test", flags = {"line_end", "new_turn", "instant"}},
    {op = "wait_idle"},
    {op = "frames", n = 2},
    {op = "append", role = "model", text = "응답을 한 글자씩 출력합니다. Tokens arrive in chunks, ", flags = {"new_turn"}},
    {op = "frames", n = 6},
    {op = "shot", name = "chat_stream_mid1"},
    {op = "append", role = "model", text = "そして日本語も混ざります。뷁 〓 ┼ end.", flags = {"line_end"}},
    {op = "frames", n = 6},
    {op = "shot", name = "chat_stream_mid2"},
    {op = "wait_idle"},
    {op = "frames", n = 2},
    {op = "shot", name = "chat_stream_done"},
    {op = "expect", counter = "glyphs_pending", cmp = "==", value = 0},
    {op = "expect", counter = "vblank_overrun", cmp = "==", value = 0},
    {op = "expect", counter = "glyphs_max",     cmp = "<=", value = 20},
  },
}
