-- Conversation list actions: START/R on an item opens Open / Rename / Delete. Rename edits the
-- title in the OSK (prefilled, ≤ 24 chars, ↵/START ok, B cancel) → CONV_RENAME 0x2F. Delete
-- asks first and needs A held 30 frames (red hold bar) → CONV_DELETE 0x38, then the list is
-- requested again (no link in tests: the refreshed list is injected as CONV_ITEMs).
local W = {op = "wait_idle"}
local function k(key, n) local t = {} for i = 1, (n or 1) do t[#t + 1] = {op = "keys", keys = {key}} t[#t + 1] = {op = "frames", n = 4} end return t end
local steps = {
  {op = "cmd", cmd = "SET_THEME", arg0 = "pocket", arg1 = "emulator"},
  {op = "cmd", cmd = "SET_CUT", arg0 = "g9"},
  {op = "cmd", cmd = "SET_LANG", arg0 = "ko"},
  {op = "cmd", cmd = "SET_SCENE", arg0 = "CHAT"},
  {op = "cmd", cmd = "SET_TITLE", text = "qwen2.5-coder:7b"},
  {op = "cmd", cmd = "LOG_CLEAR"},
  {op = "append", role = "user", text = "parse() 함수 정리해줘", flags = {"line_end", "new_turn", "instant"}},
  W,
}
local function add(...)
  for _, s in ipairs({...}) do
    if s.op then steps[#steps + 1] = s else for _, x in ipairs(s) do steps[#steps + 1] = x end end
  end
end
-- SELECT → Chats, list of 5 (current = id 7)
add(k("SELECT"), W, k("DOWN", 2), k("A"), W)
add(
  {op = "cmd", cmd = "LINK_PACKET", arg0 = 43, text = "\0\5\7\0\192\18\70\105\2\27\112\97\114\115\101\40\41\32\235\166\172\237\140\169\237\132\176\235\167\129\32\234\179\132\236\134\141\16\113\119\101\110\50\46\53\45\99\111\100\101\114\58\55\98"},
  {op = "cmd", cmd = "LINK_PACKET", arg0 = 43, text = "\1\5\6\0\176\235\69\105\1\24\67\83\86\32\237\140\140\236\132\156\32\235\178\132\234\183\184\32\236\176\190\234\184\176\8\113\119\101\110\51\58\56\98"},
  {op = "cmd", cmd = "LINK_PACKET", arg0 = 43, text = "\2\5\5\0\32\140\68\105\0\27\230\151\165\230\156\172\232\170\158\227\129\174\232\166\129\231\180\132\227\131\134\227\130\185\227\131\136\13\99\108\97\117\100\101\45\115\111\110\110\101\116"},
  {op = "cmd", cmd = "LINK_PACKET", arg0 = 43, text = "\3\5\4\0\128\5\67\105\0\83\69\120\112\108\97\105\110\32\116\104\101\32\108\105\110\107\32\112\114\111\116\111\99\111\108\32\105\110\32\116\119\111\32\108\105\110\101\115\32\112\108\101\97\115\101\44\32\119\105\116\104\32\97\32\118\101\114\121\32\108\111\110\103\32\116\105\116\108\101\32\116\104\97\116\32\103\101\116\115\32\99\117\116\10\103\112\116\45\53\45\109\105\110\105"},
  {op = "cmd", cmd = "LINK_PACKET", arg0 = 43, text = "\4\5\3\0\224\126\65\105\0\0\0"}
)
add(W)
-- item 2 ("CSV 파서 버그 찾기", id 6): START → action menu
add(k("DOWN", 2), k("START"), W, {op = "shot", name = "chats_act_menu"})
-- Rename: OSK with the title prefilled, then B cancels back to the list
add(k("DOWN"), W, k("A"), W, {op = "frames", n = 40}, {op = "shot", name = "chats_rename_osk"})
add(k("B"), W)
add({op = "expect", counter = "vblank_overrun", cmp = "==", value = 0})
-- Delete: confirm sheet, A held (bar at 20/30 frames), then the delete and the new list
add(k("R"), W, k("DOWN", 2), k("A"), W, {op = "frames", n = 40}, {op = "shot", name = "chats_delete_confirm"})
add({op = "cmd", cmd = "KEYS", arg0 = 1, arg1 = 40}, {op = "frames", n = 20}, {op = "shot", name = "chats_delete_hold"}, {op = "frames", n = 30})
add(
  {op = "cmd", cmd = "LINK_PACKET", arg0 = 43, text = "\0\4\7\0\192\18\70\105\2\27\112\97\114\115\101\40\41\32\235\166\172\237\140\169\237\132\176\235\167\129\32\234\179\132\236\134\141\16\113\119\101\110\50\46\53\45\99\111\100\101\114\58\55\98"},
  {op = "cmd", cmd = "LINK_PACKET", arg0 = 43, text = "\1\4\5\0\32\140\68\105\0\27\230\151\165\230\156\172\232\170\158\227\129\174\232\166\129\231\180\132\227\131\134\227\130\185\227\131\136\13\99\108\97\117\100\101\45\115\111\110\110\101\116"},
  {op = "cmd", cmd = "LINK_PACKET", arg0 = 43, text = "\2\4\4\0\128\5\67\105\0\83\69\120\112\108\97\105\110\32\116\104\101\32\108\105\110\107\32\112\114\111\116\111\99\111\108\32\105\110\32\116\119\111\32\108\105\110\101\115\32\112\108\101\97\115\101\44\32\119\105\116\104\32\97\32\118\101\114\121\32\108\111\110\103\32\116\105\116\108\101\32\116\104\97\116\32\103\101\116\115\32\99\117\116\10\103\112\116\45\53\45\109\105\110\105"},
  {op = "cmd", cmd = "LINK_PACKET", arg0 = 43, text = "\3\4\3\0\224\126\65\105\0\0\0"}
)
add(W, {op = "shot", name = "chats_after_delete"})
add({op = "expect", counter = "vblank_overrun", cmp = "==", value = 0})
-- English action menu
add(k("B"), k("B"), W, {op = "cmd", cmd = "SET_LANG", arg0 = "en"}, W, k("SELECT"), W, k("DOWN", 2), k("A"), W)
add(
  {op = "cmd", cmd = "LINK_PACKET", arg0 = 43, text = "\0\4\7\0\192\18\70\105\2\27\112\97\114\115\101\40\41\32\235\166\172\237\140\169\237\132\176\235\167\129\32\234\179\132\236\134\141\16\113\119\101\110\50\46\53\45\99\111\100\101\114\58\55\98"},
  {op = "cmd", cmd = "LINK_PACKET", arg0 = 43, text = "\1\4\5\0\32\140\68\105\0\27\230\151\165\230\156\172\232\170\158\227\129\174\232\166\129\231\180\132\227\131\134\227\130\185\227\131\136\13\99\108\97\117\100\101\45\115\111\110\110\101\116"},
  {op = "cmd", cmd = "LINK_PACKET", arg0 = 43, text = "\2\4\4\0\128\5\67\105\0\83\69\120\112\108\97\105\110\32\116\104\101\32\108\105\110\107\32\112\114\111\116\111\99\111\108\32\105\110\32\116\119\111\32\108\105\110\101\115\32\112\108\101\97\115\101\44\32\119\105\116\104\32\97\32\118\101\114\121\32\108\111\110\103\32\116\105\116\108\101\32\116\104\97\116\32\103\101\116\115\32\99\117\116\10\103\112\116\45\53\45\109\105\110\105"},
  {op = "cmd", cmd = "LINK_PACKET", arg0 = 43, text = "\3\4\3\0\224\126\65\105\0\0\0"}
)
add(W, k("DOWN"), k("START"), W, {op = "shot", name = "chats_act_menu_en"})
add({op = "expect", counter = "vblank_overrun", cmp = "==", value = 0})
return { timeout_frames = 4000, steps = steps }
