-- M7+ BGM (Settings > Sound > Music): PSG drums + DirectSound sample voices. The main theme on
-- the boot screen, the idle loop on the chat screen, effects stealing PSG channels on top.
-- Checks no VBlank overrun and the sound_tick cost incl. the sample mixer (TM2 cycles, max
-- over the run, counters reserved[1] >> 16): <= 10 % of a frame (28,090 cycles).
-- SOUND arg1: level | 4 BGM on | 8 reset tick stats. SndId 2 send, 3 reply, 5 approval, 10 error.
-- Scene switches and the Settings keys play their UI sounds too (transition, cursor, select).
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
    {op = "cmd", cmd = "SOUND", arg0 = 0, arg1 = 14},   -- Normal + Music on, tick stats reset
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
    -- 4 commands above + 3 scene transitions + 6 Settings key sounds (5 cursor + 1 select; a
    -- cursor tick right after another one inside the no-repeat window is dropped). Was 11 while
    -- sound_tick ran in the main loop: its frame clock stalled on heavy scene switches, which
    -- stretched the no-repeat window and also dropped a transition. It now ticks every VBlank.
    {op = "expect", counter = "snd_played", cmp = "==", value = 13},
    {op = "expect", counter = "snd_tick_max", cmp = ">", value = 0},
    {op = "expect", counter = "snd_tick_max", cmp = "<=", value = 28090},
    {op = "expect", counter = "vblank_overrun", cmp = "==", value = 0},
  },
}
