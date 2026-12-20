-- M7+ chiptune BGM (Settings > Sound > Music): the main theme on the boot screen, the idle
-- loop on the chat screen, effects stealing channels on top. Checks no VBlank overrun and
-- the sound_tick cost (TM2 cycles, max over the run, counters reserved[1] >> 16).
-- SOUND arg1: level | 4 BGM on | 8 reset tick stats. SndId 2 send, 3 reply, 5 approval, 10 error.
local W = {op = "wait_idle"}
local function k(key) return {op = "keys", keys = {key}} end
return {
  timeout_frames = 2400,
  steps = {
    {op = "cmd", cmd = "SET_THEME", arg0 = "pocket", arg1 = "emulator"},
    {op = "cmd", cmd = "SET_LANG", arg0 = "en"},
    {op = "cmd", cmd = "SET_SCENE", arg0 = "BOOT"},
    {op = "wait_idle"},
    {op = "cmd", cmd = "RESET_COUNTERS"},
    {op = "cmd", cmd = "SOUND", arg0 = 0, arg1 = 14},   -- All + Music on, tick stats reset
    {op = "psg_trace", n = 600, file = "psg_trace.txt"}, -- main theme: pickup + first 5 bars (register trace)
    {op = "cmd", cmd = "SOUND", arg0 = 2, arg1 = 6},     -- send over the BGM
    {op = "frames", n = 30},
    {op = "cmd", cmd = "SOUND", arg0 = 10, arg1 = 6},    -- error (3 channels stolen)
    {op = "frames", n = 30},
    {op = "cmd", cmd = "SOUND", arg0 = 5, arg1 = 6},     -- approval
    {op = "frames", n = 120},
    {op = "cmd", cmd = "SET_SCENE", arg0 = "CHAT"},      -- idle loop
    {op = "wait_idle"},
    {op = "frames", n = 600},
    {op = "cmd", cmd = "SOUND", arg0 = 3, arg1 = 6},     -- reply over the idle loop
    {op = "frames", n = 60},
    {op = "cmd", cmd = "SET_SCENE", arg0 = "BOOT"},
    {op = "cmd", cmd = "SET_SCENE", arg0 = "SETTINGS"},   -- Sound tile -> items, focus Music (on)
    W,
    k("DOWN"), k("DOWN"), k("RIGHT"), k("A"), W, k("DOWN"),
    W, {op = "frames", n = 2},
    {op = "shot", name = "m7_bgm_settings_en"},
    {op = "cmd", cmd = "SET_LANG", arg0 = "ko"},
    W, k("DOWN"), W, {op = "frames", n = 2},   -- language change re-enters the pane: focus Music again
    {op = "shot", name = "m7_bgm_settings_ko"},
    {op = "cmd", cmd = "SET_LANG", arg0 = "ja"},
    W, k("DOWN"), W, {op = "frames", n = 2},   -- language change re-enters the pane: focus Music again
    {op = "shot", name = "m7_bgm_settings_ja"},
    {op = "expect", counter = "snd_played", cmp = "==", value = 4},
    {op = "expect", counter = "snd_tick_max", cmp = ">", value = 0},
    {op = "expect", counter = "snd_tick_max", cmp = "<", value = 4000},
    {op = "expect", counter = "vblank_overrun", cmp = "==", value = 0},
  },
}
