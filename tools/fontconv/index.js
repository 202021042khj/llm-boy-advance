#!/usr/bin/env node
// tools/fontconv - Galmuri BDF -> GBA font data (spec 5.4-5.9, 11.5; docs/m1/contracts.md 3).
//
//   node tools/fontconv              generate rom/gen/font_* + bridge/assets/font_metrics.json
//   node tools/fontconv --selftest   round-trip check (A, 가, 뷁, あ, 漢) with ASCII art
//   flags (M1 supports defaults only): --hangul=full --kanji=jis0208 --kana=on --pack=cell --mono-cjk=fallback
//
// Exit code 1 when any coverage/metric assert fails (the build must stop).
import { existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { build, DEFAULT_FLAGS } from './build.js';

const repoRoot = resolve(dirname(fileURLToPath(import.meta.url)), '..', '..');

function parseArgs(argv) {
  const flags = { ...DEFAULT_FLAGS };
  let selftest = false, quiet = false;
  for (const a of argv) {
    if (a === '--selftest') { selftest = true; continue; }
    if (a === '--quiet' || a === '-q') { quiet = true; continue; }
    const m = /^--([a-z-]+)=(.*)$/.exec(a);
    const key = m && m[1].replace('-', '_');
    if (!m || !(key in flags)) { console.error(`fontconv: unknown argument ${a}`); process.exit(2); }
    flags[key] = m[2];
  }
  return { flags, selftest, quiet };
}

function writeIfChanged(rel, content) {
  const path = join(repoRoot, rel);
  const buf = Buffer.from(content, 'utf8');
  if (existsSync(path) && readFileSync(path).equals(buf)) return false;
  mkdirSync(dirname(path), { recursive: true });
  writeFileSync(path, buf);
  return true;
}

async function main() {
  const { flags, selftest, quiet } = parseArgs(process.argv.slice(2));
  if (selftest) {
    const { runSelftest } = await import('./selftest.js');
    process.exit(runSelftest(repoRoot) ? 0 : 1);
  }
  let res;
  try {
    res = build(repoRoot, flags);
  } catch (e) {
    console.error(`fontconv: ${e.message}`);
    process.exit(1);
  }
  const { files, report, errors, warnings } = res;
  // The report is always written so a failing build can be diagnosed.
  writeIfChanged('rom/gen/font_report.json', files.get('rom/gen/font_report.json'));
  for (const w of warnings) console.warn(`fontconv: warning: ${w}`);
  if (errors.length) {
    for (const e of errors) console.error(`fontconv: ERROR: ${e}`);
    console.error('fontconv: FAILED (see rom/gen/font_report.json)');
    process.exit(1);
  }
  let changed = 0;
  for (const [rel, content] of files) if (writeIfChanged(rel, content)) { changed++; if (!quiet) console.log(`fontconv: wrote ${rel}`); }
  const g = report.gid;
  console.log(`fontconv: ok  font_hash ${report.font_hash}  scripts ${report.scripts}  gids ${g.count} (+tofu)  kanji ${report.kanji_count}  runs ${report.run_count}  rom ${report.rom_bytes_total} B  (${changed} file(s) updated)`);
}

main();
