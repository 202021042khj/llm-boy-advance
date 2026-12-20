-- M6 Settings-lite Language / Keyboards (spec §4.13, §5.11): Lang tile in ja and ko with the
-- new Keyboards row (EN / 한 / かな), category tiles and Agent labels translated; Keyboards =
-- かな makes the chat OSK open in the かな layer.
local W = {op = "wait_idle"}
local function k(key, n) local t = {} for i = 1, (n or 1) do t[#t + 1] = {op = "keys", keys = {key}} t[#t + 1] = {op = "frames", n = 4} end return t end
local steps = {
  {op = "cmd", cmd = "SET_THEME", arg0 = "pocket", arg1 = "emulator"},
  {op = "cmd", cmd = "SET_CUT", arg0 = "g9"},
  {op = "cmd", cmd = "SET_LANG", arg0 = "ja"},
  {op = "cmd", cmd = "SET_SCENE", arg0 = "BOOT"},
  {op = "cmd", cmd = "SET_SCENE", arg0 = "SETTINGS"},
  W,
}
local function add(...)
  for _, s in ipairs({...}) do
    if s.op then steps[#steps + 1] = s else for _, x in ipairs(s) do steps[#steps + 1] = x end end
  end
end
add(k("RIGHT"), k("A"), k("DOWN"), k("RIGHT", 2), W, {op = "frames", n = 2}, {op = "shot", name = "m6_settings_lang_ja"})
add({op = "cmd", cmd = "SET_LANG", arg0 = "ko"}, W, {op = "frames", n = 2}, {op = "shot", name = "m6_settings_lang_ko"})
add(k("B"), k("DOWN"), k("A"), W, {op = "frames", n = 2}, {op = "shot", name = "m6_settings_agent_ko"})
add({op = "cmd", cmd = "SET_LANG", arg0 = "ja"}, W, {op = "frames", n = 2}, {op = "shot", name = "m6_settings_agent_ja"})
-- Keyboards = かな → OSK opens in かな (with the 変換 key)
add({op = "cmd", cmd = "SET_SCENE", arg0 = "CHAT"}, {op = "cmd", cmd = "LOG_CLEAR"}, W)
add(k("A"), W, {op = "frames", n = 60}, W, {op = "shot", name = "m6_osk_kana_start"})
add(k("B"), W)
add({op = "expect", counter = "vblank_overrun", cmp = "==", value = 0})
return { timeout_frames = 3000, steps = steps }
