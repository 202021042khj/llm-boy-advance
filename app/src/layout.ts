// Integer scaling (spec §7.1): s = floor(min((W-296)/240, (H-112)/160)) clamped 2..6.
// Below 760px wide or when 2x does not fit, hide the bezel: screen + 32px top bar only.
export function fitScreen() {
  const W = window.innerWidth, H = window.innerHeight;
  const raw = Math.floor(Math.min((W - 296) / 240, (H - 112) / 160));
  const bare = W < 760 || raw < 2;
  const s = bare
    ? Math.max(1, Math.floor(Math.min(W / 240, (H - 32) / 160)))
    : Math.min(6, W < 900 ? 2 : raw);
  document.body.classList.toggle("bare", bare);
  document.documentElement.style.setProperty("--s", String(s));
  const el = document.getElementById("scale");
  if (el) el.textContent = `${s}x${bare ? " · screen only" : ""}`;
}
