// Integer scaling (spec §7.1). Bezel overhead: 2*112 sides wide; 8 L/R tabs + 2*24 body padding
// + 28 strip high. s = floor(min((W-224)/240, (H-84)/160)) clamped 2..6; needs inner 704x404 for 2x; the window opens at 760x460 (min 720x440): M7, 720x420 left ~392 inner on macOS.
// When 2x + bezel does not fit, hide the bezel: screen + 28px strip only (scale >= 1).
export function fitScreen() {
  const W = window.innerWidth, H = window.innerHeight;
  const raw = Math.floor(Math.min((W - 224) / 240, (H - 84) / 160));
  const bare = raw < 2;
  const s = bare
    ? Math.max(1, Math.floor(Math.min(W / 240, (H - 28) / 160)))
    : Math.min(6, raw);
  document.body.classList.toggle("bare", bare);
  document.documentElement.style.setProperty("--s", String(s));
  const el = document.getElementById("scale");
  if (el) el.textContent = `${s}x${bare ? " · screen only" : ""}`;
}
