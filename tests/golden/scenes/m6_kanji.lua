-- M6 candidate sheet (spec §4.4.6): かな OSK → preedit かがくのき → 変換.
-- かがくの (row 0 か か ゛ く, row 2 の) → 変換.
-- 1 offline (no link session): local [ひらがな, カタカナ] at once, header ime.kana_only.
-- 2 "online" (PREVIEW 4: the sheet waits for KANJI_CANDIDATES): no reply for 90 f → local
--   list with "…" (timeout fallback).
-- 3 reply qid 2 from the real converter (bridge/examples/dump_m6_packets.rs, Mozc dictionary):
--   科学の / 化学の … / かがくの / カガクノ; focus moves; SELECT+← shortens the segment to
--   かがく (qid 3: 科学 / 化学 …); A commits 科学 (consumed 3) → continuous conversion of の
--   (qid 4) → A on の → input text 科学の.
local W = {op = "wait_idle"}
local function k(key, n) local t = {} for i = 1, (n or 1) do t[#t + 1] = {op = "keys", keys = {key}} t[#t + 1] = {op = "frames", n = 4} end return t end
local steps = {
  {op = "cmd", cmd = "SET_THEME", arg0 = "pocket", arg1 = "emulator"},
  {op = "cmd", cmd = "SET_CUT", arg0 = "g9"},
  {op = "cmd", cmd = "SET_LANG", arg0 = "ja"},
  {op = "cmd", cmd = "SET_SCENE", arg0 = "CHAT"},
  {op = "cmd", cmd = "SET_TITLE", text = "qwen3:8b"},
  {op = "cmd", cmd = "LOG_CLEAR"},
  {op = "append", role = "model", text = "何について調べますか？", flags = {"line_end", "new_turn", "instant"}},
  W,
}
local function add(...)
  for _, s in ipairs({...}) do
    if s.op then steps[#steps + 1] = s else for _, x in ipairs(s) do steps[#steps + 1] = x end end
  end
end
-- OSK (EN) → SELECT ×2 → かな, cursor row0 col0
add(k("A"), k("SELECT", 2))
add(k("RIGHT", 5), k("A"), k("A"))          -- か か
add(k("RIGHT", 5), k("A"))                  -- ゛ → かが
add(k("LEFT", 3), k("A"))                   -- く
add(k("DOWN", 2), k("LEFT", 3), k("A"))     -- row 2 の
add(k("DOWN"), k("RIGHT"))                  -- bottom row: space → 変換
add(W, {op = "shot", name = "m6_kana_preedit"})
-- 1 offline
add(k("A"), W, {op = "shot", name = "m6_kanji_offline"})
add({op = "expect", counter = "vblank_overrun", cmp = "==", value = 0})
add(k("B"), W)
-- 2 online, no reply → 90 f timeout (qid 1)
add({op = "cmd", cmd = "PREVIEW", arg0 = 4})
add(k("A"), {op = "frames", n = 100}, W, {op = "shot", name = "m6_kanji_timeout"})
add(k("B"), W)
-- 3 reply (qid 2)
add(k("A"), {op = "frames", n = 4})
add(
  {op = "cmd", cmd = "LINK_PACKET", arg0 = 53, text = "\2\0\2\0\1\10\0\4\4\1\9\231\167\145\229\173\166\227\129\174\4\0\9\229\140\150\229\173\166\227\129\174\4\0\9\228\190\161\233\161\141\227\129\174\4\0\9\228\184\139\233\161\142\227\129\174\4\0\9\228\184\139\229\173\166\227\129\174\4\0\9\230\173\140\229\173\166\227\129\174\4\0\9\229\174\182\229\173\166\227\129\174\4\0\9\232\143\175\229\178\179\227\129\174\4\4\12\227\129\139\227\129\140\227\129\143\227\129\174\4\8\12\227\130\171\227\130\172\227\130\175\227\131\142"}
)
add(W, {op = "frames", n = 8}, {op = "shot", name = "m6_kanji_sheet"})
add({op = "expect", counter = "vblank_overrun", cmp = "==", value = 0})
add(k("RIGHT"), W, {op = "shot", name = "m6_kanji_focus"})
-- SELECT+← : segment かがく (qid 3)
add({op = "keys", keys = {"SELECT", "LEFT"}, hold = 2}, {op = "frames", n = 4})
add(
  {op = "cmd", cmd = "LINK_PACKET", arg0 = 53, text = "\3\0\2\0\1\10\0\4\3\0\6\231\167\145\229\173\166\3\0\6\229\140\150\229\173\166\3\0\6\228\190\161\233\161\141\3\0\6\228\184\139\233\161\142\3\0\6\228\184\139\229\173\166\3\0\6\230\173\140\229\173\166\3\0\6\229\174\182\229\173\166\3\0\6\232\143\175\229\178\179\3\4\9\227\129\139\227\129\140\227\129\143\3\8\9\227\130\171\227\130\172\227\130\175"}
)
add(W, {op = "frames", n = 8}, {op = "shot", name = "m6_kanji_reseg"})
add(k("A"), {op = "frames", n = 4})          -- 科学 (consumed 3) → query の (qid 4)
add(
  {op = "cmd", cmd = "LINK_PACKET", arg0 = 53, text = "\4\0\1\0\1\9\0\1\1\1\3\227\129\174\1\0\3\228\185\139\1\0\3\233\135\142\1\0\3\231\155\167\1\0\3\232\188\137\1\0\3\228\185\151\1\0\3\229\174\163\1\4\3\227\129\174\1\8\3\227\131\142"}
)
add(W, {op = "frames", n = 8}, {op = "shot", name = "m6_kanji_continue"})
add(k("A"), W, {op = "frames", n = 8}, {op = "shot", name = "m6_kanji_done"})
add({op = "cmd", cmd = "PREVIEW", arg0 = 5})
add({op = "expect", counter = "vblank_overrun", cmp = "==", value = 0})
return { timeout_frames = 6000, steps = steps }
