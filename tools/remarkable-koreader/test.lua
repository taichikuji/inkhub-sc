-- SDK boundary tests against the release's real blitbuffer and framebuffer.
package.path = "frontend/?.lua;./?.lua;" .. package.path
local ffi=require("ffi")
local original_load=ffi.load
local calls={}
local sdk={
    inkhub_ko_init=function() return 0 end,
    inkhub_ko_width=function() return 1404 end,
    inkhub_ko_height=function() return 1872 end,
    inkhub_ko_update=function(ptr,len,x,y,w,h,full)
        assert(ptr~=nil and len==1404*1872)
        table.insert(calls,{x=x,y=y,w=w,h=h,full=full});return #calls
    end,
    inkhub_ko_wait=function() return 0 end,
    inkhub_ko_close=function() end,
    inkhub_ko_resume=function() return 0 end,
}
ffi.load=function(name,...) if name=="./libs/libinkhub_koreader.so" then return sdk end return original_load(name,...) end
local screen=require("ffi/framebuffer_inkhub"):new{}
screen:refreshPartial(20,30,40,50)
assert(calls[1].x==20 and calls[1].y==30 and calls[1].full==0)
screen:refreshFull(20,30,40,50)
assert(calls[2].full==1)
screen:refreshFlashPartial(20,30,40,50)
assert(calls[3].full==1)
screen:refreshFast(20,30,40,50)
assert(calls[4].full==0)
screen:park();screen:refreshFull();assert(#calls==4)
screen:unpark();assert(#calls==5 and calls[5].full==1)
screen:setRotationMode(1)
screen:refreshPartial(20,30,40,50)
assert(calls[6].w==50 and calls[6].h==40)
screen:setRotationMode(0)
-- No read or write of the shared owner's mapping is involved in BB painting.
local n=#calls;screen.bb:fill(require("ffi/blitbuffer").COLOR_BLACK);assert(#calls==n)
local signals={1,2,4}
sdk.inkhub_ko_signals=function() return table.remove(signals,1) or 0 end
local scheduled,events,closed,opened={}, {},0,0
local ui={
    scheduleIn=function(_,delay,fn) assert(delay==0.25);table.insert(scheduled,fn) end,
    broadcastEvent=function(_,ev) table.insert(events,ev.handler) end,
    setDirty=function(_,a,b) assert(a=="all" and b=="full") end,
}
G_reader_settings={flush=function() end}
local device={screen=screen,input_wacom="pen",input_ts="touch",input_buttons="keys",
    input={close=function() closed=closed+1 end,open=function() opened=opened+1 end,resetState=function() end}}
require("inkhub").start(device,ui)
table.remove(scheduled,1)()
assert(closed==3 and opened==3 and events[1]=="onFlushSettings")
table.remove(scheduled,1)()
assert(events[2]=="onExit" and #scheduled==0)
screen:close()
print("KOReader framebuffer and lifecycle: passed")
