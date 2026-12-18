-- Boot screen, Graphite, G9, Korean UI language.
return {
  timeout_frames = 1200,
  steps = {
    {op = "cmd", cmd = "SET_THEME", arg0 = "graphite", arg1 = "emulator"},
    {op = "cmd", cmd = "SET_CUT", arg0 = "g9"},
    {op = "cmd", cmd = "SET_LANG", arg0 = "ko"},
    {op = "cmd", cmd = "SET_SCENE", arg0 = "BOOT"},
    {op = "cmd", cmd = "RESET_COUNTERS"},
    {op = "wait_idle"},
    {op = "frames", n = 2},
    {op = "shot", name = "boot_graphite_ko"},
    {op = "expect", counter = "vblank_overrun", cmp = "==", value = 0},
    {op = "expect", counter = "glyphs_max",     cmp = "<=", value = 20},
    {op = "expect", counter = "scene", cmp = "==", value = 1},
  },
}
