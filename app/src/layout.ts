// Integer scaling (spec §7.1). Bezel overhead: 2*100 side + 2*8 surround wide,
// 20 top + 2*8 surround + 28 keys + 28 strip high.
// s = floor(min((W-216)/240, (H-92)/160)) clamped 2..6; default 720x420 lands on 2x with bezel.
// When 2x + bezel does not fit, hide the bezel: screen + 28px strip only (scale >= 1).
export function fitScreen() {
  const W = window.innerWidth, H = window.innerHeight;
  const raw = Math.floor(Math.min((W - 216) / 240, (H - 92) / 160));
  const bare = raw < 2;
  const s = bare
    ? Math.max(1, Math.floor(Math.min(W / 240, (H - 28) / 160)))
    : Math.min(6, raw);
  document.body.classList.toggle("bare", bare);
  document.documentElement.style.setProperty("--s", String(s));
  const el = document.getElementById("scale");
  if (el) el.textContent = `${s}x${bare ? " · screen only" : ""}`;
}
