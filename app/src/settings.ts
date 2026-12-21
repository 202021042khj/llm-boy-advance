// Settings window (spec §10.12.3): endpoints, keys (set once, masked last 4 back), models.
import { invoke } from "@tauri-apps/api/core";

type Ep = { id: string; name: string; base_url: string; style: string; key_set: boolean; last4: string | null };
type Cloud = { provider: string; key_set: boolean; last4: string | null };
type Model = { id: number; name: string; endpoint: string; flags: number };

const $ = <T extends HTMLElement>(s: string) => document.querySelector(s) as T;
const msg = (t: string) => { $("#msg").textContent = t; };
const esc = (s: string) => s.replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[c]!);

function keyCell(account: string, set: boolean, last4: string | null) {
  const td = document.createElement("td");
  if (set) {
    td.innerHTML = `<span class="ok">set</span> <code>${esc(last4 ?? "")}</code> `;
    const rm = document.createElement("button"); rm.textContent = "Remove";
    rm.onclick = async () => { await invoke("remove_key", { account }); msg("Key removed"); void refresh(); };
    td.appendChild(rm);
  } else {
    const inp = document.createElement("input"); inp.type = "password"; inp.autocomplete = "off"; inp.placeholder = "paste key";
    const b = document.createElement("button"); b.textContent = "Save";
    b.onclick = async () => {
      const key = inp.value; inp.value = "";
      try { const r = await invoke<{ last4: string }>("set_key", { account, key }); msg(`Saved (${r.last4})`); } catch (e) { msg(String(e)); }
      void refresh();
    };
    td.append(inp, " ", b);
  }
  return td;
}

async function refresh() {
  const r = await invoke<{ endpoints: Ep[]; cloud: Cloud[]; models: Model[] }>("list_providers");
  const eb = $("#eps tbody"); eb.innerHTML = "";
  for (const e of r.endpoints) {
    const tr = document.createElement("tr");
    tr.innerHTML = `<td>${esc(e.name)}</td><td><code>${esc(e.base_url)}</code></td><td>${esc(e.style)}</td>`;
    tr.appendChild(keyCell(`endpoint:${e.id}`, e.key_set, e.last4));
    const td = document.createElement("td"); const del = document.createElement("button"); del.textContent = "Delete";
    del.onclick = async () => { await invoke("remove_endpoint", { id: e.id }); void refresh(); };
    td.appendChild(del); tr.appendChild(td); eb.appendChild(tr);
  }
  const cb = $("#cloud tbody"); cb.innerHTML = "";
  for (const c of r.cloud) {
    const tr = document.createElement("tr"); tr.innerHTML = `<td>${esc(c.provider)}</td>`;
    tr.appendChild(keyCell(`provider:${c.provider}`, c.key_set, c.last4)); tr.appendChild(document.createElement("td")); cb.appendChild(tr);
  }
  const mb = $("#models tbody"); mb.innerHTML = "";
  for (const m of r.models) { const tr = document.createElement("tr"); tr.innerHTML = `<td>${esc(m.name)}</td><td>${esc(m.endpoint)}</td>`; mb.appendChild(tr); }
}

$("#add-ep").addEventListener("submit", async (ev) => {
  ev.preventDefault();
  const f = new FormData(ev.target as HTMLFormElement);
  try { await invoke("save_endpoint", { id: null, name: f.get("name"), baseUrl: f.get("base_url"), style: f.get("style") }); msg("Endpoint saved"); }
  catch (e) { msg(String(e)); }
  void refresh();
});
$("#rescan").addEventListener("click", async () => { await invoke("rescan"); msg("Rescanning…"); setTimeout(refresh, 1500); });
void refresh();
setInterval(refresh, 5000);

// M6: Japanese input (dictionary status, learning reset, SKK import) and the conversation list.
type Conv = { id: number; title: string; model: string; updated: number };
async function refreshIme() {
  try {
    const r = await invoke<{ ime_ja: string; conversations: Conv[]; current: number; workspace: string | null; logs: string }>("ime_info");
    $("#ws-cur").textContent = r.workspace ?? "not set";
    $("#logs-dir").textContent = r.logs;
    $("#ime-status").textContent = r.ime_ja === "full" ? "loaded" : "missing (kana only)";
    const tb = $("#convs tbody"); tb.textContent = "";
    for (const c of r.conversations) {
      const tr = document.createElement("tr");
      for (const v of [String(c.id) + (c.id === r.current ? " •" : ""), c.title || "(empty)", c.model || "—"]) { const td = document.createElement("td"); td.textContent = v; tr.appendChild(td); }
      tb.appendChild(tr);
    }
  } catch (e) { msg(String(e)); }
}
$("#ime-clear").addEventListener("click", async () => { await invoke("ime_clear_learning"); msg("Learned conversions cleared"); });
$("#skk-import").addEventListener("click", async () => {
  const path = ($("#skk-path") as HTMLInputElement).value;
  try { const n = await invoke<number>("ime_import_skk", { path }); msg(`Imported ${n} entries`); } catch (e) { msg(String(e)); }
});
void refreshIme();

// M7: agent workspace (first-run setup; spec M7 criterion 2). No folder dialog plugin: a path field.
$("#ws-form").addEventListener("submit", async (ev) => {
  ev.preventDefault();
  const path = ($("#ws-path") as HTMLInputElement).value.trim();
  if (!path) return;
  try { const root = await invoke<string>("set_workspace", { path }); msg(`Workspace: ${root}`); } catch (e) { msg(String(e)); }
  void refreshIme();
});
$("#ws-clear").addEventListener("click", async () => {
  try { await invoke<string>("set_workspace", { path: null }); msg("Workspace cleared"); } catch (e) { msg(String(e)); }
  void refreshIme();
});

// ---------------------------------------------------------------- real GBA (USB link adapter)
type UsbPort = { name: string; adapter: boolean };
type UsbStatus = { port: string; attached: boolean; inSession: boolean; bytesIn: number; bytesOut: number; error: string | null } | null;

async function refreshUsbPorts() {
  const ports = await invoke<UsbPort[]>("usb_ports");
  const sel = $<HTMLSelectElement>("#usb-port");
  sel.innerHTML = ports.length
    ? ports.map((p) => `<option value="${esc(p.name)}">${esc(p.name)}${p.adapter ? " — LLM Boy Advance Link" : ""}</option>`).join("")
    : `<option value="">no serial ports</option>`;
}

async function refreshUsbStatus() {
  const s = await invoke<UsbStatus>("usb_status");
  const el = $("#usb-status");
  if (!s) { el.textContent = "emulator"; el.className = "muted"; return; }
  if (s.inSession) { el.textContent = `GBA connected on ${s.port} (${s.bytesIn} B in, ${s.bytesOut} B out)`; el.className = "ok"; }
  else if (s.attached) { el.textContent = `adapter on ${s.port}; waiting for the GBA (turn it on with the ROM running)`; el.className = ""; }
  else { el.textContent = `${s.port}: ${s.error ?? "opening…"}`; el.className = "muted"; }
}

$("#usb-refresh").addEventListener("click", () => { void refreshUsbPorts(); });
$("#usb-form").addEventListener("submit", async (e) => {
  e.preventDefault();
  const port = $<HTMLSelectElement>("#usb-port").value;
  if (!port) { msg("No serial port selected"); return; }
  try { await invoke("usb_connect", { port }); msg(`Using the GBA on ${port}`); } catch (err) { msg(String(err)); }
  void refreshUsbStatus();
});
$("#usb-off").addEventListener("click", async () => { await invoke("usb_disconnect"); msg("Back to the emulator"); void refreshUsbStatus(); });
void refreshUsbPorts();
void refreshUsbStatus();
setInterval(() => { void refreshUsbStatus(); }, 1000);