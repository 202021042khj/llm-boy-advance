// Loads the mGBA ES module outside Vite's module graph (public/ files cannot be
// imported from src in dev). main.ts awaits globalThis.__lbaCreateMGBA.
import createMGBA from "./mgba/mgba.wrapper.js";
globalThis.__lbaCreateMGBA = createMGBA;
window.dispatchEvent(new Event("lba-mgba-loaded"));
