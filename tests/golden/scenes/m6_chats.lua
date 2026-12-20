-- M6 conversation list (CONV_LIST_REQ 0x2A → CONV_ITEM 0x2B): SELECT menu (Mode / New chat /
-- Chats / Session rules / Settings) → Chats → "+ New chat" + items (title, last model, current
-- = amber bar + "now" chip, empty title = "(empty)"). A on an item sends CONV_OPEN (no link in
-- tests); CONV_RESET{open} clears the log and the bridge re-sends the blocks.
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
  {op = "append", role = "model", text = "네, 세 단계로 나눠서 고칠게요.", flags = {"line_end", "new_turn", "instant"}},
  W,
}
local function add(...)
  for _, s in ipairs({...}) do
    if s.op then steps[#steps + 1] = s else for _, x in ipairs(s) do steps[#steps + 1] = x end end
  end
end
add(k("SELECT"), W, {op = "shot", name = "m6_menu_ko"})
add(k("DOWN", 2), k("A"), W, {op = "shot", name = "m6_chats_loading"})
add(
  {op = "cmd", cmd = "LINK_PACKET", arg0 = 43, text = "\0\5\7\0\192\18\70\105\2\27\112\97\114\115\101\40\41\32\235\166\172\237\140\169\237\132\176\235\167\129\32\234\179\132\236\134\141\16\113\119\101\110\50\46\53\45\99\111\100\101\114\58\55\98"},
  {op = "cmd", cmd = "LINK_PACKET", arg0 = 43, text = "\1\5\6\0\176\235\69\105\1\24\67\83\86\32\237\140\140\236\132\156\32\235\178\132\234\183\184\32\236\176\190\234\184\176\8\113\119\101\110\51\58\56\98"},
  {op = "cmd", cmd = "LINK_PACKET", arg0 = 43, text = "\2\5\5\0\32\140\68\105\0\27\230\151\165\230\156\172\232\170\158\227\129\174\232\166\129\231\180\132\227\131\134\227\130\185\227\131\136\13\99\108\97\117\100\101\45\115\111\110\110\101\116"},
  {op = "cmd", cmd = "LINK_PACKET", arg0 = 43, text = "\3\5\4\0\128\5\67\105\0\83\69\120\112\108\97\105\110\32\116\104\101\32\108\105\110\107\32\112\114\111\116\111\99\111\108\32\105\110\32\116\119\111\32\108\105\110\101\115\32\112\108\101\97\115\101\44\32\119\105\116\104\32\97\32\118\101\114\121\32\108\111\110\103\32\116\105\116\108\101\32\116\104\97\116\32\103\101\116\115\32\99\117\116\10\103\112\116\45\53\45\109\105\110\105"},
  {op = "cmd", cmd = "LINK_PACKET", arg0 = 43, text = "\4\5\3\0\224\126\65\105\0\0\0"}
)
add(W, {op = "shot", name = "m6_chats"})
add(k("DOWN", 2), W, {op = "shot", name = "m6_chats_focus"})
add({op = "expect", counter = "vblank_overrun", cmp = "==", value = 0})
add(k("B"), k("B"), W)
-- CONV_RESET{open} from the bridge clears the log
add({op = "cmd", cmd = "LINK_PACKET", arg0 = 46, text = "\6\0\0"}, W, {op = "shot", name = "m6_conv_reset"})
-- language: the same menu in ja and en
add({op = "cmd", cmd = "SET_LANG", arg0 = "ja"}, W, k("SELECT"), W, {op = "shot", name = "m6_menu_ja"}, k("B"), W)
add({op = "cmd", cmd = "SET_LANG", arg0 = "en"}, W, k("SELECT"), W, {op = "shot", name = "m6_menu_en"}, k("B"), W)
add({op = "expect", counter = "vblank_overrun", cmp = "==", value = 0})
return { timeout_frames = 4000, steps = steps }
