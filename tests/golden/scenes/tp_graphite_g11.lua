-- TEXT_PAGE sample: G11 body cut, graphite theme (M1 font cut x theme matrix).
return {
  timeout_frames = 1200,
  steps = {
    {op = "cmd", cmd = "SET_THEME", arg0 = "graphite", arg1 = "emulator"},
    {op = "cmd", cmd = "SET_CUT", arg0 = "g11"},
    {op = "cmd", cmd = "SET_LANG", arg0 = "en"},
    {op = "cmd", cmd = "SET_SCENE", arg0 = "TEXT_PAGE"},
    {op = "wait_idle"},
    {op = "frames", n = 2},
    {op = "cmd", cmd = "RESET_COUNTERS"},
    {op = "cmd", cmd = "TEXT_PAGE", arg0 = "g11", arg1 = "ink",
     text = "한글 다람쥐 헌 쳇바퀴에 타고파. The quick brown fox jumps over the lazy dog 0123456789. いろはにほへと ちりぬるを カタカナ 漢字. 뷁 쀍 〓 ┌─┬─┐│├┼┤└─┴─┘"},
    {op = "wait_idle"},
    {op = "frames", n = 2},
    {op = "shot", name = "tp_graphite_g11"},
    {op = "expect", counter = "vblank_overrun", cmp = "==", value = 0},
    {op = "expect", counter = "glyphs_max",     cmp = "<=", value = 20},
  },
}
