// M7 criterion 4 (open item #28): byte check of the distributed ROM header.
//   node scripts/lib/rom-header-check.mjs [rom.gba ...]   (default: both repo ROMs)
// Checks: 0x04-0x9F all zero (HEADER_LOGO=zero, no BIOS boot bitmap), fixed byte 0xB2 = 0x96,
// header complement 0xBD valid, title/code/maker are the slot values (ASCII, no Nintendo names).
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";
const repo = join(dirname(fileURLToPath(import.meta.url)), "../..");
const roms = process.argv.slice(2).length ? process.argv.slice(2)
  : ["rom/llm-boy-advance.gba", "rom/llm-boy-advance-test.gba"].map((p) => join(repo, p));
let fail = 0;
for (const p of roms) {
  const b = readFileSync(p);
  const errs = [];
  const nz = [];
  for (let i = 0x04; i <= 0x9f; i++) if (b[i] !== 0) nz.push(i);
  if (nz.length) errs.push(`0x04-0x9F: ${nz.length} non-zero bytes (first at 0x${nz[0].toString(16)})`);
  if (b[0xb2] !== 0x96) errs.push(`0xB2 = 0x${b[0xb2].toString(16)} (want 0x96)`);
  let c = 0;
  for (let i = 0xa0; i <= 0xbc; i++) c = (c - b[i]) & 0xff;
  c = (c - 0x19) & 0xff;
  if (b[0xbd] !== c) errs.push(`complement 0x${b[0xbd].toString(16)} (want 0x${c.toString(16)})`);
  const str = (o, n) => b.subarray(o, o + n).toString("latin1").replace(/\0+$/, "");
  const title = str(0xa0, 12), code = str(0xac, 4), maker = str(0xb0, 2);
  if (!/^[ -~]*$/.test(title + code + maker)) errs.push("non-ASCII title/code/maker");
  if (/nintendo|game ?boy|\bgba\b|agb/i.test(title)) errs.push(`title "${title}" names a trademark`);
  console.log(`${errs.length ? "FAIL" : "ok  "} ${p}: title="${title}" code="${code}" maker="${maker}" ver=${b[0xbc]} logo=zero${errs.length ? "\n     " + errs.join("\n     ") : ""}`);
  fail += errs.length ? 1 : 0;
}
process.exit(fail ? 1 : 0);
