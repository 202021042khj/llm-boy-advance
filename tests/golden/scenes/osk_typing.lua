-- M4 OSK typing: 두벌식 ㅎ ㅏ ㄴ ㄱ ㅡ ㄹ -> "한글" (preedit underlined while composing),
-- then kana: か + ゛ -> が, R commits.
local W = {op = "wait_idle"}
local function k(key, n) local t = {} for i = 1, (n or 1) do t[#t + 1] = {op = "keys", keys = {key}} t[#t + 1] = {op = "frames", n = 4} end return t end
local steps = {
  {op = "cmd", cmd = "SET_THEME", arg0 = "pocket", arg1 = "emulator"},
  {op = "cmd", cmd = "SET_CUT", arg0 = "g9"},
  {op = "cmd", cmd = "SET_LANG", arg0 = "ko"},
  {op = "cmd", cmd = "SET_SCENE", arg0 = "CHAT"},
  {op = "cmd", cmd = "SET_TITLE", text = "Qwen2.5-Coder-3B"},
  {op = "cmd", cmd = "LOG_CLEAR"},
  W,
}
local function add(...)
  for _, s in ipairs({...}) do
    if s.op then steps[#steps + 1] = s else for _, x in ipairs(s) do steps[#steps + 1] = x end end
  end
end
add({op = "keys", keys = {"A"}}, {op = "frames", n = 4}, {op = "keys", keys = {"SELECT"}}, {op = "frames", n = 4})        -- OSK, 한 layer, cursor row0 col0
add(k("DOWN", 2))                                                          -- row 2: ㅁㄴㅇㄹㅎㅗㅓㅏㅣ'
add(k("RIGHT", 4), k("A"))                                                 -- ㅎ
add(k("RIGHT", 3), k("A"))                                                 -- ㅏ
add(k("LEFT", 6), k("A"))                                                  -- ㄴ
add(W, {op = "shot", name = "osk_type_han_pre"})
add(k("UP"), k("RIGHT", 2), k("A"))                                        -- row1 col3 ㄱ
add(k("DOWN", 2), k("RIGHT", 3), k("A"))                                   -- row3 col6 ㅡ
add(k("UP"), k("LEFT", 3), k("A"))                                         -- row2 col3 ㄹ
add(W, {op = "shot", name = "osk_type_hangul"})
add(k("SELECT"))                                                           -- かな (flushes 글)
add(k("UP", 2), k("LEFT", 2), k("A"))                                      -- row0 col1 か
add(k("LEFT", 2), k("A"))                                                  -- row0 col10 ゛ -> が
add(W, {op = "shot", name = "osk_type_kana_pre"})
add(k("R"), W, {op = "shot", name = "osk_type_kana"})
add({op = "expect", counter = "vblank_overrun", cmp = "==", value = 0})
return { timeout_frames = 4000, steps = steps }
