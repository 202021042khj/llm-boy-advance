-- M6 offline (spec §4.12): boot type ("link ○ no partner" + desktop hint) and in-session
-- (banner over the log, chip "offline", START = queue hint). PREVIEW 3 forces the look in the
-- test build (no link partner); PREVIEW 5 turns it off. Language: ko / ja / en.
local W = {op = "wait_idle"}
local steps = {
  {op = "cmd", cmd = "SET_THEME", arg0 = "pocket", arg1 = "emulator"},
  {op = "cmd", cmd = "SET_CUT", arg0 = "g9"},
  {op = "cmd", cmd = "SET_LANG", arg0 = "ko"},
  {op = "cmd", cmd = "SET_SCENE", arg0 = "BOOT"},
  {op = "cmd", cmd = "PREVIEW", arg0 = 3},
  {op = "frames", n = 4}, W,
  {op = "shot", name = "m6_offline_boot_ko"},
  {op = "cmd", cmd = "SET_LANG", arg0 = "ja"}, {op = "frames", n = 4}, W,
  {op = "shot", name = "m6_offline_boot_ja"},
  {op = "cmd", cmd = "SET_LANG", arg0 = "en"},
  {op = "cmd", cmd = "SET_SCENE", arg0 = "CHAT"},
  {op = "cmd", cmd = "SET_TITLE", text = "qwen2.5-coder:7b"},
  {op = "cmd", cmd = "LOG_CLEAR"},
  {op = "append", role = "user", text = "summarize the diff", flags = {"line_end", "new_turn", "instant"}},
  {op = "append", role = "model", text = "Three files changed; the parser now reuses one buffer.", flags = {"line_end", "new_turn", "instant"}},
  {op = "append", role = "user", text = "and the tests too", flags = {"line_end", "new_turn", "instant"}},
  {op = "cmd", cmd = "PREVIEW", arg0 = 3},
  {op = "frames", n = 4}, W,
  {op = "shot", name = "m6_offline_chat_en"},
  {op = "cmd", cmd = "SET_LANG", arg0 = "ko"}, {op = "frames", n = 4}, W,
  {op = "shot", name = "m6_offline_chat_ko"},
  {op = "cmd", cmd = "PREVIEW", arg0 = 5},
  {op = "expect", counter = "vblank_overrun", cmp = "==", value = 0},
}
return { timeout_frames = 3000, steps = steps }
