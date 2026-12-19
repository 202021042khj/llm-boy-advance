// Joypad-mode input (spec §7.1 "키 매핑"): keyboard + Gamepad API + on-screen bezel buttons.
// Each source holds its own set; a GBA key is pressed while any source holds it.
// Ignores e.repeat and synthetic (!isTrusted) events; releases everything on blur/hidden.
// Text mode (PC keys passthrough, IME -> INPUT_COMPOSE/COMMIT, F1 toggle): main.ts setupPcTyping (M4).

import { invoke } from "@tauri-apps/api/core";

/** Synthetic joypad input is ignored and reported: Rust re-issues an open approval (M5, §10.9.4). */
function reportSynthetic(src: string) { void invoke("report_synthetic_input", { source: src }).catch(() => {}); }

export type Key = "Up" | "Down" | "Left" | "Right" | "A" | "B" | "L" | "R" | "Start" | "Select";

// Default joypad map. Backspace is B's secondary key (OSK ⌫), ShiftRight is SELECT.
export const KEYMAP: Record<string, Key> = {
  ArrowUp: "Up", ArrowDown: "Down", ArrowLeft: "Left", ArrowRight: "Right",
  KeyX: "A", KeyZ: "B", Backspace: "B", KeyA: "L", KeyS: "R",
  Enter: "Start", ShiftRight: "Select",
};

// Standard-mapping gamepad (w3c "standard" layout indices).
const PAD_BUTTONS: [number, Key][] = [
  [0, "A"], [1, "B"], [4, "L"], [5, "R"], [9, "Start"], [8, "Select"],
  [12, "Up"], [13, "Down"], [14, "Left"], [15, "Right"],
];
const AXIS = 0.5;

export interface Pad { buttonPress(n: string): void; buttonUnpress(n: string): void }
type Source = "kbd" | "pad" | "ptr";

export class Input {
  private held: Record<Source, Set<Key>> = { kbd: new Set(), pad: new Set(), ptr: new Set() };
  private pressed = new Set<Key>();
  /** PC typing mode: only arrows stay on the joypad (text goes to the IME textarea). */
  private textMode = false;
  setTextMode(on: boolean) { this.textMode = on; this.held.kbd.clear(); this.sync(); }
  onChange: (pressed: ReadonlySet<Key>) => void = () => {};

  constructor(private readonly pad: Pad) {
    window.addEventListener("keydown", (e) => {
      const k = KEYMAP[e.code];
      if (!k) return;
      if (this.textMode && !e.code.startsWith("Arrow")) return;
      e.preventDefault(); // no page scroll on arrows, no form submit on Enter
      if (!e.isTrusted) { reportSynthetic("keydown:" + e.code); return; }
      if (e.repeat) return;
      this.set("kbd", k, true);
    });
    window.addEventListener("keyup", (e) => {
      const k = KEYMAP[e.code];
      if (!k) return;
      e.preventDefault();
      if (!e.isTrusted) return;
      this.set("kbd", k, false);
    });
    window.addEventListener("blur", () => this.releaseAll());
    document.addEventListener("visibilitychange", () => { if (document.hidden) this.releaseAll(); });
    const poll = () => { this.pollGamepads(); requestAnimationFrame(poll); };
    requestAnimationFrame(poll);
  }

  /** Wire bezel <button data-key="A"> elements (pointer press/release). */
  bindButtons(root: ParentNode) {
    root.querySelectorAll<HTMLElement>("[data-key]").forEach((el) => {
      const k = el.dataset.key as Key;
      el.addEventListener("pointerdown", (e) => {
        if (!e.isTrusted) { reportSynthetic("pointer"); return; }
        el.setPointerCapture(e.pointerId);
        this.set("ptr", k, true);
      });
      const up = () => this.set("ptr", k, false);
      el.addEventListener("pointerup", up);
      el.addEventListener("pointercancel", up);
      el.addEventListener("lostpointercapture", up);
      el.addEventListener("contextmenu", (e) => e.preventDefault());
    });
  }

  releaseAll() {
    for (const s of Object.values(this.held)) s.clear();
    this.sync();
  }

  private pollGamepads() {
    const next = new Set<Key>();
    if (document.hasFocus() && navigator.getGamepads) {
      for (const gp of navigator.getGamepads()) {
        if (!gp || gp.mapping !== "standard") continue;
        for (const [i, k] of PAD_BUTTONS) if (gp.buttons[i]?.pressed) next.add(k);
        const [x = 0, y = 0] = gp.axes;
        if (x < -AXIS) next.add("Left"); else if (x > AXIS) next.add("Right");
        if (y < -AXIS) next.add("Up"); else if (y > AXIS) next.add("Down");
      }
    }
    const cur = this.held.pad;
    if (next.size === cur.size && [...next].every((k) => cur.has(k))) return;
    this.held.pad = next;
    this.sync();
  }

  private set(src: Source, k: Key, on: boolean) {
    if (on) this.held[src].add(k); else this.held[src].delete(k);
    this.sync();
  }

  private sync() {
    const want = new Set<Key>();
    for (const s of Object.values(this.held)) for (const k of s) want.add(k);
    let changed = false;
    for (const k of this.pressed) if (!want.has(k)) { this.pad.buttonUnpress(k); changed = true; }
    for (const k of want) if (!this.pressed.has(k)) { this.pad.buttonPress(k); changed = true; }
    this.pressed = want;
    if (changed) this.onChange(want);
  }
}
