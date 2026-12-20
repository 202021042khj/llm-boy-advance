-- M7 ROM sound effects (spec §4 사운드): level filter (Off silent, Quiet = approval/error/link
-- only, Normal = + UI feedback (default), All = + streaming text tick), the 8-frame no-repeat
-- rule and the 2 s error gap. SOUND arg0 = SndId, arg1 = level.
-- SndId: 1 key, 5 approval, 10 error, 13 cursor, 20 text tick.
local function snd(id, lv) return {op = "cmd", cmd = "SOUND", arg0 = id, arg1 = lv} end
local F1 = {op = "frames", n = 1}   -- counters are published after the command
return {
  timeout_frames = 1200,
  steps = {
    {op = "cmd", cmd = "SET_THEME", arg0 = "pocket", arg1 = "emulator"},
    {op = "cmd", cmd = "SET_LANG", arg0 = "en"},
    {op = "cmd", cmd = "SET_SCENE", arg0 = "BOOT"},
    {op = "wait_idle"},
    snd(1, 0), F1,                       -- Off: key click is silent
    snd(5, 0), F1,                       -- Off: even the approval chime
    {op = "expect", counter = "snd_played", cmp = "==", value = 0},
    snd(1, 1), F1,                       -- Quiet: key click filtered
    snd(13, 1), F1,                      -- Quiet: cursor filtered
    {op = "expect", counter = "snd_played", cmp = "==", value = 0},
    snd(5, 1), F1,                       -- Quiet: approval plays
    {op = "expect", counter = "snd_played", cmp = "==", value = 1},
    {op = "expect", counter = "snd_last", cmp = "==", value = 5},
    snd(0, 1),                           -- (level only; keeps the next command distinct)
    snd(5, 1), F1,                       -- within 8 frames: not repeated
    {op = "expect", counter = "snd_played", cmp = "==", value = 1},
    {op = "frames", n = 10},
    snd(1, 2), F1,                       -- Normal: key click plays
    {op = "expect", counter = "snd_last", cmp = "==", value = 1},
    snd(13, 2), F1,                      -- Normal: cursor plays
    {op = "expect", counter = "snd_last", cmp = "==", value = 13},
    snd(20, 2), F1,                      -- Normal: no text tick
    {op = "expect", counter = "snd_played", cmp = "==", value = 3},
    snd(20, 3), F1,                      -- All: text tick plays
    {op = "expect", counter = "snd_last", cmp = "==", value = 20},
    snd(10, 3), F1,                      -- error
    {op = "frames", n = 20},
    snd(10, 3), F1,                      -- error again inside 2 s: suppressed
    {op = "frames", n = 6},
    {op = "expect", counter = "snd_played", cmp = "==", value = 5},
    {op = "expect", counter = "snd_suppressed", cmp = "==", value = 7},
    snd(0, 2),                           -- back to the default level
    {op = "shot", name = "m7_sound_boot"},
    {op = "expect", counter = "vblank_overrun", cmp = "==", value = 0},
  },
}
