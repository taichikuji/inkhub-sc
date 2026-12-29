-- 2-libra2-seed-exit.lua - the build-time first start, exit side.
--
-- A KOReader USER PATCH, priority 2, which userpatch runs once UIManager is
-- ready and before reader.lua starts the app. Build-time only, like its
-- sibling; the generator strips the patches directory out of the seed.
--
-- WHY A TIMER AND NOT A COUNT OF TICKS. What has to have finished before the
-- seed is taken is: this image's own seeded defaults (reader.lua, patch 0016's
-- call into frontend/libra2seed.lua), the one-time migrations
-- (reader.lua:168), the plugin scan, every plugin's init, and the first screen
-- being built. There
-- is no single event that means "all of that has happened", so this waits a
-- fixed number of seconds and the generator then CHECKS the artefacts it
-- expected and fails if any is missing. A timer that was too short shows up as
-- a build failure naming the file that is not there, never as a short seed
-- that ships.
--
-- WHY IT LEAVES THE WAY THE EXIT MENU DOES. FileManager:onClose finalises the
-- plugins, sends SaveSettings to every widget and flushes G_reader_settings
-- (frontend/apps/filemanager/filemanager.lua:819-826); the FlushSettings
-- broadcast after it is what makes the gestures plugin write its defaults
-- (plugins/gestures.koplugin/main.lua:1383). Quitting without them produced a
-- seed with no settings/gestures.lua in it, which is one more file the device
-- would have had to write on the first start. Measured, not assumed: the file
-- appears in the seed only with these two calls in.
local UIManager = require("ui/uimanager")

local after = tonumber(os.getenv("LIBRA2_SEED_QUIT_AFTER")) or 5

UIManager:scheduleIn(after, function()
    print("libra2-seed: first start done, leaving the way the Exit menu does")
    local FileManager = require("apps/filemanager/filemanager")
    if FileManager.instance then
        FileManager.instance:onClose()
    end
    UIManager:flushSettings()
    if _G.LIBRA2_SEED_REPORT then
        _G.LIBRA2_SEED_REPORT()
    end
    UIManager:quit(0)
end)
