-- M7 ROM sound effects (spec §4 사운드): level filter (Off silent, Quiet = approval/error/link
-- only), the 8-frame no-repeat rule and the 2 s error gap. SOUND arg0 = SndId, arg1 = level.
-- SndId: 1 key, 5 approval, 10 error.
return {
  timeout_frames = 1200,
  steps = {
    {op = "cmd", cmd = "SET_THEME", arg0 = "pocket", arg1 = "emulator"},
    {op = "cmd", cmd = "SET_LANG", arg0 = "en"},
    {op = "cmd", cmd = "SET_SCENE", arg0 = "BOOT"},
    {op = "wait_idle"},
    {op = "cmd", cmd = "SOUND", arg0 = 1, arg1 = 0},   -- Off: key click is silent
    {op = "frames", n = 1},   -- counters are published after the command
    {op = "cmd", cmd = "SOUND", arg0 = 5, arg1 = 0},   -- Off: even the approval chime
    {op = "frames", n = 1},   -- counters are published after the command
    {op = "expect", counter = "snd_played", cmp = "==", value = 0},
    {op = "cmd", cmd = "SOUND", arg0 = 1, arg1 = 1},   -- Quiet: key click filtered
    {op = "frames", n = 1},   -- counters are published after the command
    {op = "expect", counter = "snd_played", cmp = "==", value = 0},
    {op = "cmd", cmd = "SOUND", arg0 = 5, arg1 = 1},   -- Quiet: approval plays
    {op = "frames", n = 1},   -- counters are published after the command
    {op = "expect", counter = "snd_played", cmp = "==", value = 1},
    {op = "expect", counter = "snd_last", cmp = "==", value = 5},
    {op = "cmd", cmd = "SOUND", arg0 = 0, arg1 = 1},   -- (level only; keeps the next command distinct)
    {op = "cmd", cmd = "SOUND", arg0 = 5, arg1 = 1},   -- within 8 frames: not repeated
    {op = "frames", n = 1},   -- counters are published after the command
    {op = "expect", counter = "snd_played", cmp = "==", value = 1},
    {op = "frames", n = 10},
    {op = "cmd", cmd = "SOUND", arg0 = 1, arg1 = 2},   -- All: key click plays
    {op = "frames", n = 1},   -- counters are published after the command
    {op = "expect", counter = "snd_last", cmp = "==", value = 1},
    {op = "cmd", cmd = "SOUND", arg0 = 10, arg1 = 2},  -- error
    {op = "frames", n = 1},   -- counters are published after the command
    {op = "frames", n = 20},
    {op = "cmd", cmd = "SOUND", arg0 = 10, arg1 = 2},  -- error again inside 2 s: suppressed
    {op = "frames", n = 1},   -- counters are published after the command
    {op = "frames", n = 6},
    {op = "expect", counter = "snd_played", cmp = "==", value = 3},
    {op = "expect", counter = "snd_suppressed", cmp = "==", value = 5},
    {op = "shot", name = "m7_sound_boot"},
    {op = "expect", counter = "vblank_overrun", cmp = "==", value = 0},
  },
}
