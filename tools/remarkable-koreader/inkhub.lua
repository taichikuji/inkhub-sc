-- SPDX-License-Identifier: GPL-2.0-or-later
-- Called after UIManager exists. Park runs in the UI thread: no render can
-- race the claim release, and the private page survives the parent's cover.
local M = {}
function M.start(Device, UIManager)
    local Event = require("ui/event")
    local ffi = require("ffi")
    require("ffi/posix_h")
    local bit = require("bit")
    local screen = Device.screen
    local function publish(name, text)
        local path=assert(os.getenv(name), "Missing InkHub lifecycle path: "..name)
        local f=assert(io.open(path..".new", "w")); f:write(text); f:close()
        assert(os.rename(path..".new",path))
    end
    local function exit()
        UIManager:broadcastEvent(Event:new("Exit"))
    end
    local function tick()
        local flags=screen.sdk.inkhub_ko_signals()
        if bit.band(flags,4)~=0 then exit(); return end
        if bit.band(flags,1)~=0 then
            UIManager:broadcastEvent(Event:new("FlushSettings"))
            G_reader_settings:flush()
            for _,path in ipairs({Device.input_wacom,Device.input_ts,Device.input_buttons}) do Device.input:close(path) end
            screen:park()
            publish("LIBRA2_PANEL_FILE","sleep\n")
            -- Signals interrupt usleep. The UI is intentionally stopped until
            -- the session has finished drawing its cover and waking the panel.
            repeat
                ffi.C.usleep(50000)
                flags=screen.sdk.inkhub_ko_signals()
                if bit.band(flags,4)~=0 then exit(); return end
            until bit.band(flags,2)~=0
            screen:unpark()
            for _,path in ipairs({Device.input_wacom,Device.input_ts,Device.input_buttons}) do Device.input:open(path) end
            Device.input:resetState()
            UIManager:setDirty("all","full")
        end
        UIManager:scheduleIn(0.25,tick)
    end
    UIManager:scheduleIn(0.25,tick)
    publish("LIBRA2_APP_READY_FILE","ready\n")
end
return M
