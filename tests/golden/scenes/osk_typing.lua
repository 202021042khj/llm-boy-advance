-- M4 OSK typing (design pass 2 layout): 두벌식 ㅎ ㅏ ㄴ ㄱ ㅡ ㄹ -> "한글" (preedit = amber block
-- + orange underline while composing), then kana: か + ゛ -> が, R commits, then (in 123, M6: かな has 変換 there) the ".,?"
-- multi-tap key (". -> ,").
-- Rows: 0 ㅂㅈㄷㄱㅅㅛㅕㅑㅐㅔ / 1 ㅁㄴㅇㄹㅎㅗㅓㅏㅣ / 2 ⇧ㅋㅌㅊㅍㅠㅜㅡ← / 3 한/EN space .,? send.
-- Up/down picks the key whose centre is nearest (rows of 9 keys sit half a key to the right).
local W = {op = "wait_idle"}
local function k(key, n) local t = {} for i = 1, (n or 1) do t[#t + 1] = {op = "keys", keys = {key}} t[#t + 1] = {op = "frames", n = 4} end return t end
local steps = {
  {op = "cmd", cmd = "SET_THEME", arg0 = "pocket", arg1 = "emulator"},
  {op = "cmd", cmd = "SET_CUT", arg0 = "g9"},
  {op = "cmd", cmd = "SET_LANG", arg0 = "ko"},
  {op = "cmd", cmd = "SET_SCENE", arg0 = "CHAT"},
  {op = "cmd", cmd = "SET_TITLE", text = "Qwen2.5-Coder-3B"},
  {op = "cmd", cmd = "LOG_CLEAR"},
  {op = "append", role = "model", text = "parse() 고쳤어요. 더 할 일 있나요?", flags = {"line_end", "new_turn", "instant"}},
  W,
}
local function add(...)
  for _, s in ipairs({...}) do
    if s.op then steps[#steps + 1] = s else for _, x in ipairs(s) do steps[#steps + 1] = x end end
  end
end
add({op = "keys", keys = {"A"}}, {op = "frames", n = 4}, {op = "keys", keys = {"SELECT"}}, {op = "frames", n = 4})        -- OSK, 한 layer, cursor row0 col0
add(k("DOWN"))                                                             -- row1 col0 ㅁ
add(k("RIGHT", 4), k("A"))                                                 -- ㅎ
add(k("RIGHT", 3), k("A"))                                                 -- ㅏ
add(k("LEFT", 6), k("A"))                                                  -- ㄴ
add(W, {op = "shot", name = "osk_type_han_pre"})
add(k("UP"), k("RIGHT", 2), k("A"))                                        -- row0 col3 ㄱ
add(k("DOWN", 2), k("RIGHT", 4), k("A"))                                   -- row1 col3 -> row2 col3 -> col7 ㅡ
add(k("UP"), k("LEFT", 4), k("A"))                                         -- row1 col7 -> col3 ㄹ
add(W, {op = "shot", name = "osk_type_hangul"})
add(k("SELECT"))                                                           -- かな (flushes 글), cursor row1 col3
add(k("UP"), k("RIGHT", 2), k("A"))                                        -- row0 col5 か
add(k("RIGHT", 5), k("A"))                                                 -- row0 col10 ゛ -> が
add(W, {op = "shot", name = "osk_type_kana_pre"})
add(k("R"), W, {op = "shot", name = "osk_type_kana"})
add(k("SELECT"))                                                           -- M6: ".,?" is 変換 in かな → 123 layer
add(k("DOWN", 3), k("LEFT"), k("A"), k("A"))                               -- bottom row (send) -> ".,?" twice -> ","
add(W, {op = "shot", name = "osk_type_punct"})
add({op = "expect", counter = "vblank_overrun", cmp = "==", value = 0})
return { timeout_frames = 4000, steps = steps }
