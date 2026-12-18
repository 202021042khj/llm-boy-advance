#!/usr/bin/env node
// pngdiff: exact RGB comparison of two PNGs (contract docs/m1/contracts.md 7.3).
//
//   node tools/pngdiff <actual.png> <golden.png> [diff.png]
//
// Exit codes: 0 identical (0 differing pixels), 1 different (pixels or size),
//             2 error (missing file, bad PNG, bad usage).
// Alpha is ignored. When a diff path is given and the images differ in pixels,
// a diff PNG is written: differing pixels magenta, the rest a dimmed golden.
// Output: one human line on stdout, plus a JSON line prefixed "PNGDIFF_JSON "
// so scripts can parse it without depending on the human wording.

import fs from 'node:fs';
import { decodePng, encodePng, compareImages } from './png.js';

function report(obj, human) {
  console.log(human);
  console.log('PNGDIFF_JSON ' + JSON.stringify(obj));
}

function main(argv) {
  const args = argv.slice(2);
  if (args.length < 2 || args.length > 3 || args.includes('-h') || args.includes('--help')) {
    console.error('usage: node tools/pngdiff <actual.png> <golden.png> [diff.png]');
    return 2;
  }
  const [actualPath, goldenPath, diffPath] = args;
  let actual, golden;
  try {
    actual = decodePng(fs.readFileSync(actualPath));
  } catch (e) {
    console.error(`pngdiff: cannot read actual ${actualPath}: ${e.message}`);
    return 2;
  }
  try {
    golden = decodePng(fs.readFileSync(goldenPath));
  } catch (e) {
    console.error(`pngdiff: cannot read golden ${goldenPath}: ${e.message}`);
    return 2;
  }
  const r = compareImages(actual, golden);
  if (!r.sameSize) {
    report(
      { result: 'size', actual: [actual.width, actual.height], golden: [golden.width, golden.height] },
      `DIFFERENT size: actual ${actual.width}x${actual.height}, golden ${golden.width}x${golden.height}`,
    );
    return 1;
  }
  if (r.diffCount === 0) {
    if (diffPath && fs.existsSync(diffPath)) fs.rmSync(diffPath, { force: true });
    report({ result: 'same', diff: 0, total: r.total }, `SAME (${r.total} pixels)`);
    return 0;
  }
  if (diffPath) {
    try {
      fs.writeFileSync(diffPath, encodePng(r.diff));
    } catch (e) {
      console.error(`pngdiff: cannot write diff ${diffPath}: ${e.message}`);
      return 2;
    }
  }
  const f = r.firstDiff;
  report(
    { result: 'pixels', diff: r.diffCount, total: r.total, first: f, diff_png: diffPath || null },
    `DIFFERENT: ${r.diffCount} of ${r.total} pixels; first at (${f.x},${f.y}) actual rgb(${f.actual}) golden rgb(${f.golden})` +
      (diffPath ? `; diff -> ${diffPath}` : ''),
  );
  return 1;
}

process.exitCode = main(process.argv);
