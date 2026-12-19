-- Settings, design pass 2 (d3_settings.png): 2-pane control panel. Graphite/en categories,
-- cursor moved down two tiles (Model -> Theme -> Link), Pocket/en, Paper/ko (settings re-enters
-- on theme/lang change), then Pocket items: Lang pane (A, DOWN), Theme pane toggle, and the
-- M5 Agent preview (MB_CMD_PREVIEW 1: dummy toggles + Risk chips, test only).
local W = {op = "wait_idle"}
local function k(key) return {op = "keys", keys = {key}} end
return {
  timeout_frames = 2400,
  steps = {
    {op = "cmd", cmd = "SET_THEME", arg0 = "graphite", arg1 = "emulator"},
    {op = "cmd", cmd = "SET_CUT", arg0 = "g9"},
    {op = "cmd", cmd = "SET_LANG", arg0 = "en"},
    {op = "cmd", cmd = "SET_SCENE", arg0 = "SETTINGS"},
    {op = "cmd", cmd = "RESET_COUNTERS"},
    W, {op = "frames", n = 2},
    {op = "shot", name = "settings_graphite_en"},
    k("DOWN"), k("DOWN"),
    W, {op = "frames", n = 2},
    {op = "shot", name = "settings_graphite_en_cursor"},
    {op = "cmd", cmd = "SET_THEME", arg0 = "pocket", arg1 = "emulator"},
    W, {op = "frames", n = 2},
    {op = "shot", name = "settings_pocket_en"},
    {op = "cmd", cmd = "SET_THEME", arg0 = "paper", arg1 = "emulator"},
    {op = "cmd", cmd = "SET_LANG", arg0 = "ko"},
    W, {op = "frames", n = 2},
    {op = "shot", name = "settings_paper_ko"},
    {op = "cmd", cmd = "SET_THEME", arg0 = "pocket", arg1 = "emulator"},
    {op = "cmd", cmd = "SET_LANG", arg0 = "en"},
    {op = "cmd", cmd = "SET_SCENE", arg0 = "BOOT"},
    {op = "cmd", cmd = "SET_SCENE", arg0 = "SETTINGS"},      -- from BOOT: Model tile, category focus
    W,
    k("RIGHT"), k("A"), k("DOWN"),                       -- Lang tile -> items, focus Text size
    W, {op = "frames", n = 2},
    {op = "shot", name = "settings_lang_items"},
    k("B"), k("LEFT"), k("DOWN"), k("A"), k("DOWN"), k("DOWN"), k("A"),   -- back, Theme tile, Motion toggle off
    W, {op = "frames", n = 2},
    {op = "shot", name = "settings_theme_items"},
    k("A"),                                              -- motion back on
    {op = "cmd", cmd = "SET_LANG", arg0 = "ko"},
    {op = "cmd", cmd = "PREVIEW", arg0 = 1},
    W, {op = "frames", n = 2},
    {op = "shot", name = "settings_agent_m5"},
    {op = "cmd", cmd = "PREVIEW", arg0 = 0},
    {op = "cmd", cmd = "SET_SCENE", arg0 = "BOOT"},
    {op = "cmd", cmd = "SET_SCENE", arg0 = "SETTINGS"},
    k("DOWN"), k("RIGHT"), k("A"),                       -- Agent tile (normal use: real Approvals only)
    W, {op = "frames", n = 2},
    {op = "shot", name = "settings_agent"},
    {op = "expect", counter = "vblank_overrun", cmp = "==", value = 0},
    {op = "expect", counter = "glyphs_max",     cmp = "<=", value = 20},
    {op = "expect", counter = "scene", cmp = "==", value = 3},
  },
}
