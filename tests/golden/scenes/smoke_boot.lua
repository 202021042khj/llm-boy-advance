-- Harness smoke scene: proves mailbox handshake, counters, wait_idle and
-- screenshots work end to end. Boot screen, Graphite (emulator gamma), G9.
return {
  timeout_frames = 1200,
  steps = {
    {op = "cmd", cmd = "SET_THEME", arg0 = "graphite", arg1 = "emulator"},
    {op = "cmd", cmd = "SET_CUT", arg0 = "g9"},
    {op = "cmd", cmd = "SET_LANG", arg0 = "en"},
    {op = "cmd", cmd = "SET_SCENE", arg0 = "BOOT"},
    {op = "cmd", cmd = "RESET_COUNTERS"},
    {op = "wait_idle"},
    {op = "frames", n = 2},
    {op = "shot", name = "smoke_boot"},
    {op = "expect", counter = "scene", cmp = "==", value = 1},
    {op = "expect", counter = "busy", cmp = "==", value = 0},
  },
}
