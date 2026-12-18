-- Scene template. Copy to tests/golden/scenes/<scene_name>.lua (the runner
-- only picks up tests/golden/scenes/*.lua; this file is never run).
-- Each scene starts in a fresh mGBA from reset. Shot names must be unique over
-- all scenes; the golden is tests/golden/<shot>.png.
--
-- Symbolic args (numbers also work):
--   SET_SCENE  arg0: BOOT CHAT SETTINGS TEXT_PAGE
--   SET_THEME  arg0: graphite paper phosphor high_contrast   arg1: emulator hardware
--   SET_CUT    arg0: g7 g9 g11
--   SET_LANG   arg0: ko en ja
--   SET_SPEED  arg0: natural fast instant
--   LOG_APPEND arg0 / append role: user model system code
--   TEXT_PAGE  arg0: g7 g9 g11 mono7 mono9   arg1: PalRole name ("ink", "ink-hi", ...)
-- Keys: A B SELECT START RIGHT LEFT UP DOWN R L
-- Counters: magic frame vblank_overrun commit_count oam_used oam_used_max
--   vram_bg_bytes vram_obj_bytes dma_bytes_last dma_bytes_max glyphs_last
--   glyphs_max glyphs_pending dirty_pending commit_vcount_start
--   commit_vcount_end scene busy
-- After the last step the harness also checks vblank_overrun == 0,
-- glyphs_max <= 20, oam_used_max <= 128, dma_bytes_max <= 8192.
-- Invalid UTF-8 for tofu tests: use Lua escapes, e.g. text = "A\xFF\xC3B".
return {
  timeout_frames = 1800,              -- whole scene budget in frames (default 1800)
  steps = {
    {op = "cmd", cmd = "SET_THEME", arg0 = "graphite", arg1 = "emulator"},
    {op = "cmd", cmd = "SET_CUT", arg0 = "g9"},
    {op = "cmd", cmd = "SET_LANG", arg0 = "en"},
    {op = "cmd", cmd = "SET_SCENE", arg0 = "CHAT"},
    {op = "cmd", cmd = "SET_TITLE", text = "qwen2.5-coder:7b"},
    {op = "cmd", cmd = "RESET_COUNTERS"},
    {op = "append", role = "user",  text = "この関数、なんでこんなに遅いの？", flags = {"line_end", "new_turn"}},
    {op = "append", role = "model", text = "parse()가 루프마다 Vec을 새로 만들어서 느려.", flags = {"line_end", "new_turn"}},
    {op = "wait_idle"},               -- glyphs_pending == 0, dirty_pending == 0, busy == 0 (3 frames)
    {op = "frames", n = 2},           -- let the last commit reach the screen
    {op = "keys", keys = {"DOWN"}, hold = 4},
    {op = "wait_idle"},
    {op = "frames", n = 2},
    {op = "shot", name = "template_example"},
    {op = "expect", counter = "vblank_overrun", cmp = "==", value = 0},
    {op = "expect", counter = "glyphs_max",     cmp = "<=", value = 20},
  },
}
