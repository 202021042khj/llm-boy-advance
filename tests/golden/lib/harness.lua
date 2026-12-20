-- LLM Boy Advance golden-screenshot harness (mGBA nightly Lua, contract
-- docs/m1/contracts.md section 7.2). Not run directly: scripts/test-golden.ps1
-- concatenates  prelude + this file + scene + "lba_run(SCENE)"  into
-- tests/golden/out/<scene>/run.generated.lua and starts
--   mGBA.exe --script run.generated.lua rom/llm-boy-advance-test.gba
--
-- Prelude globals (baked in by the runner; mGBA's Lua has no os.getenv):
--   LBA_OUT_DIR    absolute output folder, forward slashes, exists already
--   LBA_SCENE_NAME scene name (file name without .lua)
--   LBA_MB_ADDR    address of lba_test_mailbox  (EWRAM, from the .map)
--   LBA_TC_ADDR    address of lba_test_counters (EWRAM, from the .map)
--
-- Only emu:read8/16/32, emu:write8/16/32, emu:screenshot, io.open and
-- callbacks:add("frame") are used. Everything runs from the frame callback
-- as a state machine (one frame = one tick), never blocking.
--
-- Outputs in LBA_OUT_DIR: LOADED, <shot>.png, result.json, DONE (always last,
-- also after a failure or a Lua error).
--
-- Scene format (see tests/golden/lib/scene_template.lua):
--   return { timeout_frames = 1800, steps = { {op=...}, ... } }
--   op = "cmd"       cmd = MbCmd name without MB_CMD_ (e.g. "SET_THEME"),
--                    arg0/arg1 = number or symbolic name (see ARG_NAMES),
--                    text = UTF-8 payload (<= 1024 bytes)
--   op = "append"    LOG_APPEND shorthand: role = user|model|system|code
--                    (or 0..3), text, flags = {"line_end","new_turn","instant"}
--   op = "wait_idle" until glyphs_pending == 0 && dirty_pending == 0 &&
--                    busy == 0 for IDLE_FRAMES consecutive frames
--   op = "frames"    n = frames to wait
--   op = "keys"      keys = {"A","DOWN",...}, hold = frames (default 1);
--                    sends MB_CMD_KEYS, then waits hold + 1 frames
--   op = "shot"      name = golden name (unique over all scenes) -> <name>.png
--   op = "expect"    counter = LbaTestCounters field, cmp = == <= < >= >, value
--   op = "snapshot"  MB_CMD_SNAPSHOT (counters copied into mailbox.snap)
--   op = "psg_trace" n = frames, file = name: every frame, one line of the readable PSG
--                    registers (hex, 0x60 62 68 70 72 78 7C 80) -> <file> (M7+ BGM cross-check)
-- timeout_frames bounds the whole scene (boot wait included); exceeding it
-- fails the scene with a timeout.

local LBA_MB_MAGIC = 0x4D41424C
local LBA_TC_MAGIC = 0x4341424C
local PAYLOAD_MAX = 1024
local DEFAULT_TIMEOUT_FRAMES = 1800
local IDLE_FRAMES = 3          -- consecutive settled frames for wait_idle
local FULL_RETRY_FRAMES = 4    -- MB_ST_FULL: resend after this many frames

-- LbaTestMailbox offsets (rom/src/core/test_mailbox.h, frozen by static asserts)
local MB = {
  magic = 0x00, version = 0x04, size = 0x06, ready = 0x08, cmd = 0x09,
  status = 0x0A, seq = 0x0C, ack_seq = 0x0E, arg0 = 0x10, arg1 = 0x14,
  len = 0x18, snap_seq = 0x1A, snap = 0x20, payload = 0x60,
}

-- LbaTestCounters fields: name, offset, byte width (order = struct order)
local TC_FIELDS = {
  {"magic", 0x00, 4}, {"frame", 0x04, 4}, {"vblank_overrun", 0x08, 4},
  {"commit_count", 0x0C, 4}, {"oam_used", 0x10, 2}, {"oam_used_max", 0x12, 2},
  {"vram_bg_bytes", 0x14, 4}, {"vram_obj_bytes", 0x18, 4},
  {"dma_bytes_last", 0x1C, 4}, {"dma_bytes_max", 0x20, 4},
  {"glyphs_last", 0x24, 2}, {"glyphs_max", 0x26, 2}, {"glyphs_pending", 0x28, 2},
  {"dirty_pending", 0x2A, 2}, {"commit_vcount_start", 0x2C, 2},
  {"commit_vcount_end", 0x2E, 2}, {"scene", 0x30, 4}, {"busy", 0x34, 4},
  -- M7 sound: last SndId, sounds played, sounds suppressed (level / 8f rule / error gap)
  {"snd_last", 0x38, 2}, {"snd_played", 0x3A, 2}, {"snd_suppressed", 0x3C, 2}, {"snd_tick_max", 0x3E, 2},
}
local TC = {}
for _, f in ipairs(TC_FIELDS) do TC[f[1]] = f end

local CMD = {
  SET_SCENE = 1, LOG_CLEAR = 2, LOG_APPEND = 3, SET_THEME = 4, SET_CUT = 5,
  KEYS = 6, SNAPSHOT = 7, RESET_COUNTERS = 8, SET_LANG = 9, SET_TITLE = 10,
  SET_SPEED = 11, TEXT_PAGE = 12, LINK_PACKET = 13, PREVIEW = 14, SOUND = 15, BOOT_ANIM = 16,
}
local STATUS_NAME = { [0] = "OK", "UNKNOWN_CMD", "BAD_ARG", "FULL", "WRONG_SCENE" }
local MB_ST_FULL = 3

-- libtonc KEY_* bits
local KEY = {
  A = 0x0001, B = 0x0002, SELECT = 0x0004, START = 0x0008, RIGHT = 0x0010,
  LEFT = 0x0020, UP = 0x0040, DOWN = 0x0080, R = 0x0100, L = 0x0200,
}

local ROLE = { user = 0, model = 1, system = 2, code = 3 }
local APPEND_FLAG = { line_end = 0x01, new_turn = 0x02, instant = 0x04 }
local PAL_ROLE = {
  ["paper"] = 0, ["paper-2"] = 1, ["paper-3"] = 2, ["rule"] = 3, ["ink-dim"] = 4,
  ["ink"] = 5, ["ink-hi"] = 6, ["accent"] = 7, ["accent-dim"] = 8, ["add"] = 9,
  ["add-bg"] = 10, ["del"] = 11, ["del-bg"] = 12, ["stderr"] = 13,
  ["code-dim"] = 14, ["reserved"] = 15,
}
local CUT = { g7 = 0, g9 = 1, g11 = 2, mono7 = 3, mono9 = 4 }

-- Symbolic argument names per command: ARG_NAMES[cmd][1|2][name] = number
local ARG_NAMES = {
  SET_SCENE  = { { BOOT = 1, CHAT = 2, SETTINGS = 3, TEXT_PAGE = 4, MODELS = 6 } },
  LOG_APPEND = { ROLE },
  SET_THEME  = { { graphite = 0, paper = 1, phosphor = 2, high_contrast = 3, pocket = 4 },
                 { emulator = 0, hardware = 1 } },
  SET_CUT    = { CUT },
  SET_LANG   = { { ko = 0, en = 1, ja = 2 } },
  SET_SPEED  = { { natural = 0, fast = 1, instant = 2 } },
  TEXT_PAGE  = { CUT, PAL_ROLE },
}

local CMP = {
  ["=="] = function(a, b) return a == b end,
  ["<="] = function(a, b) return a <= b end,
  ["<"]  = function(a, b) return a < b end,
  [">="] = function(a, b) return a >= b end,
  [">"]  = function(a, b) return a > b end,
}

-- Checked automatically after the last step (M1 criteria 3 and 4).
local AUTO_EXPECTS = {
  {counter = "vblank_overrun", cmp = "==", value = 0},
  {counter = "glyphs_max",     cmp = "<=", value = 20},
  {counter = "oam_used_max",   cmp = "<=", value = 128},
  {counter = "dma_bytes_max",  cmp = "<=", value = 8192},
}

-------------------------------------------------------------------------------
-- small utilities
-------------------------------------------------------------------------------
local function write_file(name, text)
  local f = io.open(LBA_OUT_DIR .. "/" .. name, "wb")
  if f then f:write(text) f:close() end
end

local function json_str(s)
  s = tostring(s)
  s = s:gsub('[%c"\\]', function(c)
    if c == '"' then return '\\"' end
    if c == "\\" then return "\\\\" end
    if c == "\n" then return "\\n" end
    if c == "\r" then return "\\r" end
    if c == "\t" then return "\\t" end
    return string.format("\\u%04x", c:byte())
  end)
  return '"' .. s .. '"'
end

local function json_val(v)
  local t = type(v)
  if t == "number" then
    if v == math.floor(v) then return string.format("%d", v) end
    return tostring(v)
  elseif t == "boolean" then return v and "true" or "false"
  elseif t == "nil" then return "null"
  elseif t == "string" then return json_str(v)
  elseif t == "table" then
    if #v > 0 or next(v) == nil then
      local parts = {}
      for i = 1, #v do parts[i] = json_val(v[i]) end
      return "[" .. table.concat(parts, ",") .. "]"
    end
    local keys = {}
    for k in pairs(v) do keys[#keys + 1] = tostring(k) end
    table.sort(keys)
    local parts = {}
    for _, k in ipairs(keys) do parts[#parts + 1] = json_str(k) .. ":" .. json_val(v[k]) end
    return "{" .. table.concat(parts, ",") .. "}"
  end
  return json_str(tostring(v))
end

local function hex(n) return string.format("0x%08X", n) end

-------------------------------------------------------------------------------
-- memory access
-------------------------------------------------------------------------------
local function mb_r8(off)  return emu:read8(LBA_MB_ADDR + off) end
local function mb_r16(off) return emu:read16(LBA_MB_ADDR + off) end
local function mb_r32(off) return emu:read32(LBA_MB_ADDR + off) end
local function mb_w8(off, v)  emu:write8(LBA_MB_ADDR + off, v) end
local function mb_w16(off, v) emu:write16(LBA_MB_ADDR + off, v) end
local function mb_w32(off, v) emu:write32(LBA_MB_ADDR + off, v) end

local function tc_read(name)
  local f = TC[name]
  if not f then error("unknown counter '" .. tostring(name) .. "'") end
  local a = LBA_TC_ADDR + f[2]
  if f[3] == 2 then return emu:read16(a) end
  return emu:read32(a)
end

local function tc_all()
  local t = {}
  for _, f in ipairs(TC_FIELDS) do t[f[1]] = tc_read(f[1]) end
  return t
end

local function resolve_arg(cmdname, which, v)
  if v == nil then return 0 end
  if type(v) == "number" then return math.floor(v) end
  local names = ARG_NAMES[cmdname] and ARG_NAMES[cmdname][which]
  local n = names and names[v]
  if n == nil then
    error(string.format("%s: unknown arg%d name '%s'", cmdname, which - 1, tostring(v)))
  end
  return n
end

-------------------------------------------------------------------------------
-- runner
-------------------------------------------------------------------------------
function lba_run(scene)
  write_file("LOADED", LBA_SCENE_NAME .. "\n")

  local timeout = (type(scene) == "table" and scene.timeout_frames) or DEFAULT_TIMEOUT_FRAMES
  local steps = (type(scene) == "table" and scene.steps) or {}

  local frame = 0           -- frame callbacks seen by this script
  local phase = "boot"      -- boot -> steps -> done
  local idx = 1             -- current step (1-based)
  local st = {}             -- per-step state, reset when a step finishes
  local seq = 0
  local failures = {}
  local shots = {}
  local expects = {}
  local finished = false
  local done_written = false

  local function fail(msg)
    failures[#failures + 1] = msg
  end

  local function step_label(i)
    local s = steps[i]
    if type(s) ~= "table" then return "step " .. i end
    local extra = s.cmd or s.name or s.counter or s.role or ""
    return string.format("step %d (%s%s)", i, tostring(s.op), extra ~= "" and (" " .. tostring(extra)) or "")
  end

  local function finish()
    if finished then return end
    finished = true
    phase = "done"
    local counters = {}
    local ok_read = pcall(function() counters = tc_all() end)
    if not ok_read then fail("could not read counters at the end") end
    if ok_read and counters.magic ~= LBA_TC_MAGIC then
      fail("counters magic is " .. hex(counters.magic or 0) .. ", expected " .. hex(LBA_TC_MAGIC))
    end
    if ok_read then
      for _, e in ipairs(AUTO_EXPECTS) do
        local v = counters[e.counter]
        local pass = CMP[e.cmp](v, e.value)
        expects[#expects + 1] = {counter = e.counter, cmp = e.cmp, value = e.value, actual = v, ok = pass, auto = true}
        if not pass then
          fail(string.format("auto expect %s %s %d failed (actual %d)", e.counter, e.cmp, e.value, v))
        end
      end
    end
    local result = {
      scene = LBA_SCENE_NAME,
      ok = (#failures == 0),
      frames = frame,
      failures = failures,
      shots = shots,
      expects = expects,
      counters = counters,
    }
    write_file("result.json", json_val(result) .. "\n")
    write_file("DONE", (#failures == 0 and "ok" or "fail") .. "\n")
    done_written = true
  end

  -- Writes one command (payload -> arg0 -> arg1 -> len -> seq -> cmd last).
  local function send(cmd, arg0, arg1, text)
    text = text or ""
    if #text > PAYLOAD_MAX then error("payload is " .. #text .. " bytes (max " .. PAYLOAD_MAX .. ")") end
    for i = 1, #text do mb_w8(MB.payload + i - 1, text:byte(i)) end
    mb_w32(MB.arg0, arg0 or 0)
    mb_w32(MB.arg1, arg1 or 0)
    mb_w16(MB.len, #text)
    seq = (seq + 1) & 0xFFFF
    if seq == 0 then seq = 1 end
    mb_w16(MB.seq, seq)
    mb_w8(MB.cmd, cmd)
    return seq
  end

  -- Generic command step. Returns "done", "wait", or raises on failure.
  -- After the ack, st.post frames are waited (KEYS hold).
  local function run_cmd(cmdname, arg0, arg1, text, post)
    local code = CMD[cmdname]
    if not code then error("unknown command '" .. tostring(cmdname) .. "'") end
    if st.phase == nil then
      if (st.retry or 0) > 0 then st.retry = st.retry - 1 return "wait" end
      if mb_r8(MB.cmd) ~= 0 then return "wait" end   -- previous command still in flight
      st.seq = send(code, arg0, arg1, text)
      st.phase = "sent"
      return "wait"
    elseif st.phase == "sent" then
      if mb_r8(MB.cmd) ~= 0 or mb_r16(MB.ack_seq) ~= st.seq then return "wait" end
      local status = mb_r8(MB.status)
      if status == MB_ST_FULL then
        st.phase = nil
        st.retry = FULL_RETRY_FRAMES
        return "wait"
      end
      if status ~= 0 then
        error(string.format("%s returned status %d (%s)", cmdname, status, STATUS_NAME[status] or "?"))
      end
      st.phase = "post"
      st.left = post or 0
    end
    if st.phase == "post" then
      if st.left > 0 then st.left = st.left - 1 return "wait" end
      return "done"
    end
    return "wait"
  end

  local OPS = {}

  OPS.cmd = function(s)
    local name = s.cmd
    if st.args == nil then
      st.args = { resolve_arg(name, 1, s.arg0), resolve_arg(name, 2, s.arg1) }
    end
    return run_cmd(name, st.args[1], st.args[2], s.text, 0)
  end

  OPS.append = function(s)
    if st.args == nil then
      local flags = 0
      for _, fl in ipairs(s.flags or {}) do
        local b = APPEND_FLAG[fl]
        if not b then error("unknown append flag '" .. tostring(fl) .. "'") end
        flags = flags | b
      end
      st.args = { resolve_arg("LOG_APPEND", 1, s.role or "model"), flags }
    end
    return run_cmd("LOG_APPEND", st.args[1], st.args[2], s.text or "", 0)
  end

  OPS.keys = function(s)
    if st.args == nil then
      local mask = 0
      for _, k in ipairs(s.keys or {}) do
        local b = KEY[k]
        if not b then error("unknown key '" .. tostring(k) .. "'") end
        mask = mask | b
      end
      local hold = math.max(1, math.floor(s.hold or 1))
      st.args = { mask, hold }
    end
    return run_cmd("KEYS", st.args[1], st.args[2], nil, st.args[2] + 1)
  end

  OPS.snapshot = function(s)
    return run_cmd("SNAPSHOT", 0, 0, nil, 0)
  end

  local PSG_REGS = {0x60, 0x62, 0x68, 0x70, 0x72, 0x78, 0x7C, 0x80}
  OPS.psg_trace = function(s)
    if st.lines == nil then st.lines = {} end
    local parts = {}
    for i, r in ipairs(PSG_REGS) do parts[i] = string.format("%04x", emu:read16(0x04000000 + r)) end
    st.lines[#st.lines + 1] = table.concat(parts, " ")
    if #st.lines >= (s.n or 1) then
      write_file(s.file or "psg_trace.txt", table.concat(st.lines, "\n") .. "\n")
      return "done"
    end
    return "wait"
  end

  OPS.wait_idle = function(s)
    local idle = tc_read("glyphs_pending") == 0 and tc_read("dirty_pending") == 0
      and tc_read("busy") == 0 and mb_r8(MB.cmd) == 0
    st.count = idle and ((st.count or 0) + 1) or 0
    if st.count >= (s.frames or IDLE_FRAMES) then return "done" end
    return "wait"
  end

  OPS.frames = function(s)
    if st.left == nil then
      st.left = math.floor(s.n or 1)
      if st.left <= 0 then return "done" end
      return "wait"
    end
    st.left = st.left - 1
    if st.left <= 0 then return "done" end
    return "wait"
  end

  OPS.shot = function(s)
    local name = s.name
    if type(name) ~= "string" or not name:match("^[%w_%-]+$") then
      error("shot needs a name of [A-Za-z0-9_-] (got " .. tostring(name) .. ")")
    end
    for _, n in ipairs(shots) do
      if n == name then error("duplicate shot name '" .. name .. "'") end
    end
    emu:screenshot(LBA_OUT_DIR .. "/" .. name .. ".png")
    shots[#shots + 1] = name
    return "done"
  end

  OPS.expect = function(s)
    local cmp = CMP[s.cmp or "=="]
    if not cmp then error("bad cmp '" .. tostring(s.cmp) .. "'") end
    local v = tc_read(s.counter)
    local pass = cmp(v, s.value)
    expects[#expects + 1] = {counter = s.counter, cmp = s.cmp or "==", value = s.value, actual = v, ok = pass, step = idx}
    if not pass then
      fail(string.format("%s: expect %s %s %s failed (actual %d)", step_label(idx), s.counter, s.cmp or "==", tostring(s.value), v))
    end
    return "done"
  end

  local function tick()
    frame = frame + 1
    if frame > timeout then
      if phase == "boot" then
        fail(string.format("timeout after %d frames waiting for mailbox (magic %s, ready %d) at %s",
          timeout, hex(mb_r32(MB.magic)), mb_r8(MB.ready), hex(LBA_MB_ADDR)))
      else
        fail(string.format("timeout after %d frames in %s", timeout, step_label(idx)))
      end
      finish()
      return
    end

    if phase == "boot" then
      if mb_r32(MB.magic) == LBA_MB_MAGIC and mb_r8(MB.ready) == 1 then
        if mb_r16(MB.version) ~= 1 or mb_r16(MB.size) ~= 0x460 then
          fail(string.format("mailbox version/size %d/0x%X, expected 1/0x460", mb_r16(MB.version), mb_r16(MB.size)))
          finish()
          return
        end
        seq = mb_r16(MB.seq)
        phase = "steps"
      else
        return
      end
    end

    -- Run as many instant steps as possible this frame; stop at the first wait.
    local budget = 64
    while phase == "steps" and budget > 0 do
      budget = budget - 1
      if idx > #steps then finish() return end
      local s = steps[idx]
      local op = type(s) == "table" and OPS[s.op]
      if not op then error(step_label(idx) .. ": unknown op '" .. tostring(type(s) == "table" and s.op) .. "'") end
      local r = op(s)
      if r == "done" then
        idx = idx + 1
        st = {}
      else
        return
      end
    end
  end

  local function on_frame()
    if finished then return end
    local ok, err = pcall(tick)
    if not ok then
      fail(step_label(idx) .. ": lua error: " .. tostring(err))
      pcall(finish)
      finished = true
      if not done_written then
        write_file("result.json", json_val({scene = LBA_SCENE_NAME, ok = false, frames = frame,
          failures = failures, shots = shots, expects = expects, counters = {}}) .. "\n")
        write_file("DONE", "fail\n")
        done_written = true
      end
    end
  end

  if type(scene) ~= "table" or type(scene.steps) ~= "table" then
    fail("scene file must return a table with a steps list")
    -- finish needs emu; defer to the first frame
  end
  callbacks:add("frame", on_frame)
end
