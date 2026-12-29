// SPDX-License-Identifier: GPL-2.0-or-later
//! KOReader's single-threaded Lua FFI boundary. All hardware and wire policy
//! stays in the SDK. KOReader owns a private RGB565 buffer, never our mapping.
use std::{cell::RefCell, sync::atomic::{AtomicU32, Ordering}};
use libra2_ui::{fb::Framebuffer, refresh::{Refresh, Region}, twotone::Quantise};
use slint::platform::software_renderer::Rgb565Pixel;

thread_local! { static PANEL: RefCell<Option<Framebuffer>> = const { RefCell::new(None) }; }
static SIGNALS: AtomicU32 = AtomicU32::new(0);
extern "C" fn signal(sig: libc::c_int) {
    SIGNALS.fetch_or(match sig { libc::SIGUSR1=>1, libc::SIGUSR2=>2, _=>4 }, Ordering::Relaxed);
}
fn guarded(f: impl FnOnce()->Result<i32,String>) -> i32 {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)) {
        Ok(Ok(value))=>value,
        Ok(Err(e))=>{eprintln!("inkhub-koreader: {e}");-1},
        Err(_)=>{eprintln!("inkhub-koreader: SDK panic contained at FFI boundary");-1},
    }
}
#[no_mangle]
pub extern "C" fn inkhub_ko_init() -> i32 { guarded(|| {
    let profile=inkhub_platform::current().ok_or("Unsupported device")?;
    if !profile.storage.private_tree {return Err("This adapter is for supervised reMarkables".into());}
    let parent=unsafe {libc::getppid()};
    if unsafe {libc::prctl(libc::PR_SET_PDEATHSIG,libc::SIGKILL)}!=0 || unsafe {libc::getppid()}!=parent || parent==1 {
        return Err("Could not bind app lifetime to its supervisor".into());
    }
    for sig in [libc::SIGUSR1,libc::SIGUSR2,libc::SIGTERM] {
        let mut action:libc::sigaction=unsafe {std::mem::zeroed()};
        action.sa_sigaction=signal as *const () as usize;
        unsafe {libc::sigemptyset(&mut action.sa_mask)};
        if unsafe {libc::sigaction(sig,&action,std::ptr::null_mut())}!=0 {return Err("Cannot install lifecycle handler".into());}
    }
    open()?;
    Ok(0)
}) }
fn open()->Result<(),String> {
    let panel=Framebuffer::open("/dev/fb0").map_err(|e|e.to_string())?;
    PANEL.with(|p|*p.borrow_mut()=Some(panel));
    Ok(())
}
#[no_mangle]
pub extern "C" fn inkhub_ko_width()->i32 {PANEL.with(|p|p.borrow().as_ref().map_or(0,|p|p.logical_size().0 as i32))}
#[no_mangle]
pub extern "C" fn inkhub_ko_height()->i32 {PANEL.with(|p|p.borrow().as_ref().map_or(0,|p|p.logical_size().1 as i32))}
#[no_mangle]
pub extern "C" fn inkhub_ko_signals()->u32 {SIGNALS.swap(0,Ordering::Relaxed)}
#[no_mangle]
pub extern "C" fn inkhub_ko_resume()->i32 {guarded(|| {open()?;Ok(0)})}
#[no_mangle]
pub extern "C" fn inkhub_ko_close() {PANEL.with(|p|*p.borrow_mut()=None);}
fn valid_rect(width:usize,height:usize,x:usize,y:usize,w:usize,h:usize)->bool {
    w>0 && h>0 && x.checked_add(w).is_some_and(|v|v<=width) && y.checked_add(h).is_some_and(|v|v<=height)
}
/// `pixels` is KOReader's RGB565 blitbuffer, physical portrait layout. Lua
/// keeps it alive across this synchronous call. The SDK copies before return.
#[no_mangle]
pub unsafe extern "C" fn inkhub_ko_update(pixels:*const u16,len:usize,x:usize,y:usize,w:usize,h:usize,full:i32)->i32 {
    guarded(|| PANEL.with(|p| {
        let p=p.borrow();let panel=p.as_ref().ok_or("Display is parked")?;
        let (width,height)=panel.logical_size();
        if pixels.is_null() || (pixels as usize)%std::mem::align_of::<Rgb565Pixel>()!=0 || len!=width*height || !valid_rect(width,height,x,y,w,h) {
            return Err("Invalid pixel buffer or damage rectangle".into());
        }
        let src=unsafe {std::slice::from_raw_parts(pixels.cast::<Rgb565Pixel>(),len)};
        let refresh=if full!=0 { Refresh {waveform:2,mode:1,region:Region::WholePanel} }
            else {Refresh {waveform:257,mode:0,region:Region::Painted}};
        let marker=panel.paint(refresh,|paint| {
            if full!=0 {paint.frame(src,width);} else {paint.rect_quantised(src,width,x,y,w,h,Quantise::Off);}
        }).ok_or("Display did not accept the update")?;
        if libra2_ui::fb::panel_fault_seen() {return Err("Display owner reported a panel fault".into());}
        Ok(marker as i32)
    }))
}
#[no_mangle]
pub extern "C" fn inkhub_ko_wait(marker:u32)->i32 {guarded(|| PANEL.with(|p| {
    if marker!=0 {p.borrow().as_ref().ok_or("Display is parked")?.wait_for_update(marker).map_err(|e|e.to_string())?;}
    Ok(0)
}))}

#[cfg(test)] mod tests {
    use super::*;
    #[test] fn rectangles_are_checked_before_any_pointer_read() {
        assert!(valid_rect(1404,1872,0,0,1404,1872));
        assert!(!valid_rect(1404,1872,1404,0,1,1));
        assert!(!valid_rect(1404,1872,usize::MAX,0,1,1));
        assert!(!valid_rect(1404,1872,0,0,0,1));
    }
    #[test] fn signals_are_coalesced_and_consumed() {
        SIGNALS.store(0,Ordering::Relaxed);signal(libc::SIGUSR1);signal(libc::SIGUSR2);signal(libc::SIGTERM);
        assert_eq!(inkhub_ko_signals(),7);assert_eq!(inkhub_ko_signals(),0);
    }
    #[test] fn rgb565_abi_is_one_aligned_word() {
        assert_eq!(std::mem::size_of::<Rgb565Pixel>(),2);
        assert_eq!(std::mem::align_of::<Rgb565Pixel>(),2);
    }
}
