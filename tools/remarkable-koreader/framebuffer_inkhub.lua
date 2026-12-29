-- SPDX-License-Identifier: GPL-2.0-or-later
local ffi = require("ffi")
local BB = require("ffi/blitbuffer")
ffi.cdef[[
int inkhub_ko_init(void);
int inkhub_ko_width(void);
int inkhub_ko_height(void);
uint32_t inkhub_ko_signals(void);
int inkhub_ko_resume(void);
void inkhub_ko_close(void);
int inkhub_ko_update(const uint16_t *, size_t, size_t, size_t, size_t, size_t, int);
int inkhub_ko_wait(uint32_t);
]]
local sdk = ffi.load("./libs/libinkhub_koreader.so")
local fb = { sdk = sdk, marker = 0, parked = false }
function fb:init()
    assert(sdk.inkhub_ko_init() == 0, "InkHub display could not be opened")
    self.width, self.height = sdk.inkhub_ko_width(), sdk.inkhub_ko_height()
    self.bb = BB.new(self.width, self.height, BB.TYPE_BBRGB16)
    self.bb:fill(BB.COLOR_WHITE)
    fb.parent.init(self)
end
function fb:submit(x,y,w,h,full)
    if self.parked then return end
    x,y,w,h = self.bb:getBoundedRect(x or 0,y or 0,w or self.bb:getWidth(),h or self.bb:getHeight())
    x,y,w,h = self.bb:getPhysicalRect(x,y,w,h)
    local bb = self.full_bb or self.bb
    local marker = sdk.inkhub_ko_update(ffi.cast("const uint16_t *", bb.data),
        self.width*self.height,x,y,w,h,full and 1 or 0)
    assert(marker >= 0, "InkHub display refused the frame")
    self.marker = marker
end
function fb:refreshFullImp(x,y,w,h) self:submit(x,y,w,h,true) end
function fb:refreshPartialImp(x,y,w,h) self:submit(x,y,w,h,false) end
function fb:refreshWaitForLastImp()
    if not self.parked then assert(sdk.inkhub_ko_wait(self.marker)==0, "InkHub display wait failed") end
end
function fb:park()
    self:refreshWaitForLastImp()
    self.parked=true
    sdk.inkhub_ko_close()
end
function fb:unpark()
    assert(sdk.inkhub_ko_resume()==0, "InkHub display could not resume")
    self.parked=false
    self:refreshFull()
end
function fb:close()
    sdk.inkhub_ko_close()
    if self.full_bb then self.full_bb:free(); self.full_bb=nil end
    if self.bb then self.bb:free(); self.bb=nil end
end
return require("ffi/framebuffer"):extend(fb)
