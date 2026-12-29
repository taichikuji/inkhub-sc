-- 1-libra2-seed-stand-down.lua - the build-time first start, panel side.
--
-- This is a KOReader USER PATCH (frontend/userpatch.lua), priority 1, which
-- means it runs early in reader.lua, before the device is probed. It exists
-- only inside scripts/in-container/build-koreader-seed.sh: nothing here ships
-- to a device, and the generator deletes the patches directory out of the seed
-- before the seed is written.
--
-- WHAT IT STANDS DOWN, AND WHAT IT DELIBERATELY DOES NOT.
--
-- The panel. KOReader's Kobo backend opens /dev/fb0 and asks it for its fixed
-- and variable screen info (ffi/framebuffer_linux.lua init/reinit); there is no
-- framebuffer in a build container and a regular file will not answer an
-- ioctl. So the panel is replaced by KOReader's OWN dummy framebuffer,
-- ffi/framebuffer_dummy.lua, which is a blitbuffer and a set of no-op refresh
-- methods. Its init hardcodes 600x800; the size is taken from the environment
-- here so the generator can prove the seed does not depend on it.
--
-- The two evdev nodes. Kobo:init asks FBInk to scan for input devices and,
-- when that finds nothing, falls back to opening /dev/input/event0 and
-- event1, which raises. Input.opened_devices is KOReader's own "do not open
-- this twice" table (frontend/device/input.lua:344), so naming the two paths
-- in it is the supported way to say they are already accounted for. The
-- fake_events pipe is NOT named: the C module makes that one itself and it
-- works in a container, so it is left alone.
--
-- NOTHING ELSE IS TOUCHED. Every migration, every plugin, every first-run
-- default and every settings write below this line is KOReader's own code
-- doing its own work. That is the whole point of the round: the seed is what
-- a first start produces, not a list of keys somebody typed out.
--
-- G_reader_settings is opened here rather than waited for. reader.lua opens it
-- at :39, after this patch runs, and device/input pulls in gesturedetector,
-- which reads the global at load time. Opening it early on the same path is
-- harmless: reader.lua replaces the global with its own LuaSettings over the
-- same file a moment later, this one is never flushed, and the keys
-- gesturedetector reads are absent in both.
local BB = require("ffi/blitbuffer")
local FBBase = require("ffi/framebuffer")
local FBDummy = require("ffi/framebuffer_dummy")

local width = tonumber(os.getenv("LIBRA2_SEED_FB_W")) or 600
local height = tonumber(os.getenv("LIBRA2_SEED_FB_H")) or 800

FBDummy.init = function(self)
    self.bb = BB.new(width, height)
    self.bb:fill(BB.COLOR_WHITE)
    FBBase.init(self)
end
package.loaded["ffi/framebuffer_mxcfb"] = FBDummy

local DataStorage = require("datastorage")
local LuaSettings = require("luasettings")
if not G_reader_settings then
    G_reader_settings = LuaSettings:open(DataStorage:getDataDir() .. "/settings.reader.lua")
end

local Input = require("device/input")
Input.opened_devices["/dev/input/event0"] = true
Input.opened_devices["/dev/input/event1"] = true

-- Count every settings flush, so the generator can report how much of the
-- first start's cost is being taken off the device rather than guessing at it.
-- LuaSettings:flush is the write: it fsyncs the file and, when the directory
-- changed, the directory too (frontend/util.lua writeToFile).
local flushes = {}
local total = 0
local upstream_flush = LuaSettings.flush
LuaSettings.flush = function(self, ...)
    local path = self.file or "(no file)"
    flushes[path] = (flushes[path] or 0) + 1
    total = total + 1
    return upstream_flush(self, ...)
end

_G.LIBRA2_SEED_REPORT = function()
    print(string.format("libra2-seed: settings flushes: %d", total))
    local paths = {}
    for path in pairs(flushes) do
        paths[#paths + 1] = path
    end
    table.sort(paths)
    for _, path in ipairs(paths) do
        print(string.format("libra2-seed: flushes %5d  %s", flushes[path], path))
    end
end

print(string.format("libra2-seed: panel stood down at %dx%d, evdev nodes accounted for",
    width, height))
