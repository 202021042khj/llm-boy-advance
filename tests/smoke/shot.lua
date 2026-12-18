-- Headless smoke test: run N frames, save a screenshot, write a DONE marker.
-- Run with the mGBA nightly Qt frontend: mGBA.exe --script tests/smoke/shot.lua rom.gba
-- The outer runner (scripts/smoke-rom.ps1) kills mGBA once the marker appears.

-- mGBA's Lua has no os.getenv, so the runner substitutes this placeholder
-- with an absolute path and runs a generated copy of this file.
local OUT_DIR = "__OUT_DIR__"
local FRAMES = 120
local frames = 0
local done = false

local function mark(name, text)
  local m = io.open(OUT_DIR .. "/" .. name, "w")
  if m then m:write(text or "ok") m:close() end
end

mark("LOADED")

local function onFrame()
  if done then return end
  frames = frames + 1
  if frames >= FRAMES then
    done = true
    emu:screenshot(OUT_DIR .. "/boot.png")
    mark("DONE")
  end
end

-- The script may load before the ROM; hook frames once a game is running.
callbacks:add("frame", onFrame)
callbacks:add("start", function() mark("STARTED") end)
