-- M7+ boot title animation (Motion Full). BOOT_ANIM arg0 2 = show frame arg1 and hold it
-- (the animation is a pure function of its frame number). Frames: 5 drop, 16 bounce,
-- 44 shine across the logo, 122 robot blink + antenna, 76 settled (no effect active: must
-- equal the static boot screen pixel for pixel, checked against boot_pocket_en by the
-- harness compare below). Ends with arg0 0 (static again) so later scenes are unaffected.
local function hold(t) return {op = "cmd", cmd = "BOOT_ANIM", arg0 = 2, arg1 = t} end
local W = {op = "wait_idle"}
return {
  timeout_frames = 2400,
  steps = {
    {op = "cmd", cmd = "SET_THEME", arg0 = "pocket", arg1 = "emulator"},
    {op = "cmd", cmd = "SET_CUT", arg0 = "g9"},
    {op = "cmd", cmd = "SET_LANG", arg0 = "en"},
    {op = "cmd", cmd = "SET_SCENE", arg0 = "BOOT"},
    W,
    {op = "cmd", cmd = "RESET_COUNTERS"},
    hold(5), W, {op = "frames", n = 8}, {op = "shot", name = "m7_boot_anim_drop"},
    hold(16), W, {op = "frames", n = 8}, {op = "shot", name = "m7_boot_anim_bounce"},
    hold(44), W, {op = "frames", n = 8}, {op = "shot", name = "m7_boot_anim_shine"},
    hold(122), W, {op = "frames", n = 8}, {op = "shot", name = "m7_boot_anim_blink"},
    hold(100), W, {op = "frames", n = 8}, {op = "shot", name = "m7_boot_anim_sparkle"},
    hold(76), W, {op = "frames", n = 8}, {op = "shot", name = "m7_boot_anim_settled"},
    {op = "expect", counter = "oam_used_max", cmp = "<=", value = 32},
    {op = "expect", counter = "vblank_overrun", cmp = "==", value = 0},
    {op = "cmd", cmd = "BOOT_ANIM", arg0 = 0, arg1 = 0},
    W,
  },
}
