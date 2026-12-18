// Minimal keyboard -> GBA key mapping (full bezel later). Ignores auto-repeat,
// releases everything on blur/hidden so keys never stick.
const MAP: Record<string, string> = {
  ArrowUp: "Up", ArrowDown: "Down", ArrowLeft: "Left", ArrowRight: "Right",
  KeyX: "A", KeyZ: "B", KeyA: "L", KeyS: "R", Enter: "Start", Backspace: "Select",
};

export interface Pad { buttonPress(n: string): void; buttonUnpress(n: string): void }

export function bindKeyboard(pad: Pad) {
  const down = new Set<string>();
  const releaseAll = () => { for (const b of down) pad.buttonUnpress(b); down.clear(); };
  window.addEventListener("keydown", (e) => {
    const b = MAP[e.code];
    if (!b) return;
    e.preventDefault();
    if (e.repeat || down.has(b)) return;
    down.add(b);
    pad.buttonPress(b);
  });
  window.addEventListener("keyup", (e) => {
    const b = MAP[e.code];
    if (!b) return;
    e.preventDefault();
    if (down.delete(b)) pad.buttonUnpress(b);
  });
  window.addEventListener("blur", releaseAll);
  document.addEventListener("visibilitychange", () => { if (document.hidden) releaseAll(); });
}
