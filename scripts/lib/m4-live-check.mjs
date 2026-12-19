// M4 criterion 1 check over the LBA_STATUS JSON of scripts/test-m4-live.sh.
import fs from "node:fs";
const [, , jsonPath, pngPath] = process.argv;
const st = JSON.parse(fs.readFileSync(jsonPath, "utf8"));
const c = st.chat;
if (st.screenshot && pngPath) fs.writeFileSync(pngPath, Buffer.from(st.screenshot.split(",")[1], "base64"));
const rows = [];
const chk = (name, ok, val) => rows.push([ok ? "PASS" : "FAIL", name, JSON.stringify(val)]);
chk("ROM chat result present", !!c && c.magic === 0x4841424c, c && c.magic);
if (c) {
  chk("model selected", c.modelSelected >= 1, c.modelSelected);
  chk("4 messages sent (ko, en, ja, long)", c.turnsSent >= 4, c.turnsSent);
  chk("4 accepted", c.accepts >= 4, c.accepts);
  chk("4 TURN_END", c.turnEnds >= 4, c.turnEnds);
  chk("streamed text (STREAM_APPEND)", c.appendsRx > 0 && c.bytesRx > 0, [c.appendsRx, c.bytesRx]);
  chk("STOP sent once (B held 30f)", c.stopsSent === 1, c.stopsSent);
  chk("last TURN_END reason = stopped(2)", c.lastReason === 2, c.lastReason);
  chk("'◼ stopped' shown", c.stoppedShown >= 1, c.stoppedShown);
  chk("no ERROR packets", c.errorsRx === 0, c.errorsRx);
  chk("PC input commits reached ROM", c.commitsRx >= 4, c.commitsRx);
}
chk("no app errors", !(st.errors || []).length, st.errors);
for (const r of rows) console.log(r.join("  "));
console.log("title:", c && c.title, "| last line:", c && c.lastLine);
const fail = rows.filter((r) => r[0] === "FAIL").length;
console.log(fail ? `M4 live: ${fail} FAIL` : "M4 live: PASS");
process.exit(fail ? 1 : 0);
