// M5 live/mock approval E2E check over the LBA_STATUS JSON of scripts/test-m5-live.sh.
import fs from "node:fs";
const [, , jsonPath, pngPath, filePath] = process.argv;
const st = JSON.parse(fs.readFileSync(jsonPath, "utf8"));
const c = st.chat, e = st.engine;
if (st.screenshot && pngPath) fs.writeFileSync(pngPath, Buffer.from(st.screenshot.split(",")[1], "base64"));
const rows = [];
const chk = (name, ok, val) => rows.push([ok ? "PASS" : "FAIL", name, JSON.stringify(val)]);
chk("ROM chat result present", !!c && c.magic === 0x4841424c, c && c.magic);
chk("engine stats present", !!e, !!e);
if (c && e) {
  chk("agent mode (1)", e.mode === 1, e.mode);
  chk("tool cards reached the ROM", c.cardsRx >= 2, c.cardsRx);
  chk("approval sheet shown (APPROVAL_REQ)", c.approvalsRx >= 1 && e.approvals_sent >= 1, [c.approvalsRx, e.approvals_sent]);
  chk("ROM sent a decision", c.apprSent >= 1, c.apprSent);
  chk("bridge accepted it (gate passed)", e.approvals_accepted >= 1 && e.approvals_rejected === 0, [e.approvals_accepted, e.approvals_rejected]);
  chk("TURN_END", c.turnEnds >= 1, c.turnEnds);
}
const txt = filePath && fs.existsSync(filePath) ? fs.readFileSync(filePath, "utf8") : "";
chk("file edited in the workspace", txt.includes("hello from the agent"), txt.trim());
chk("no app errors", !(st.errors || []).length, st.errors);
for (const r of rows) console.log(r.join("  "));
const fail = rows.filter((r) => r[0] === "FAIL").length;
console.log(fail ? `M5 live: ${fail} FAIL` : "M5 live: PASS");
process.exit(fail ? 1 : 0);
