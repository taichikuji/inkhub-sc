//! The handle, and every raw pointer in the workspace.
//!
//! WHY THIS FILE IS IN THE SYS CRATE AND NOT THE SAFE ONE. Round 2's brief
//! asks for two things at once: `crengine-sys` is the raw FFI, and no unsafe
//! code appears outside it. Both can be true only if the sys crate also owns
//! the calls, because calling an `extern "C"` function is itself unsafe. So it
//! does. Every method below is one call and nothing else, with the length of
//! every buffer taken from the slice rather than from the caller's word for
//! it, which is what makes them sound to call from safe code:
//!
//! * the pointer is non null and live for as long as the `View`, because
//!   `create` is the only way to get one and `Drop` is the only way to lose
//!   it;
//! * the shim null checks every argument it is given and returns
//!   `CRE_ERR_ARG` rather than reading through anything;
//! * no buffer handed across is kept: the shim copies into it and returns;
//! * nothing throws, by the header's own rule, so no C++ exception can unwind
//!   through a Rust frame.
//!
//! The safe API is in the `crengine` crate, which carries
//! `#![forbid(unsafe_code)]` and calls only what is here.

use core::ffi::{c_char, c_int, CStr};
use std::ptr::NonNull;

use crate::ffi;

/// A live `cre_view`. Freed on drop, and there is no other way to free it.
pub struct View {
    ptr: NonNull<ffi::cre_view>,
}

// SAFETY: a view is a plain heap object on the C side and its address does not
// depend on the thread that made it, so moving one between threads is fine.
// Sync is NOT implemented and must not be: the engine's font manager and its
// hyphenation dictionary list are process globals (crengine_shim.cpp names
// them, and the shim's README says which calls touch them), so two threads
// using the engine at the same moment would race inside crengine. The
// `crengine` crate goes one further and allows one live Engine per process.
unsafe impl Send for View {}

impl View {
    /// `cre_create`. On failure the code comes back and the text is on the
    /// process wide slot, which [`global_last_error`] reads.
    pub fn create() -> Result<View, c_int> {
        let mut raw: *mut ffi::cre_view = std::ptr::null_mut();
        // SAFETY: cre_create writes one pointer through the out parameter and
        // touches nothing else. raw is a live local.
        let rc = unsafe { ffi::cre_create(&mut raw) };
        if rc != ffi::CRE_OK {
            return Err(rc);
        }
        match NonNull::new(raw) {
            Some(ptr) => Ok(View { ptr }),
            // The header promises a view on CRE_OK. If that is ever untrue,
            // say so as an internal error rather than carry a null onwards.
            None => Err(ffi::CRE_ERR_INTERNAL),
        }
    }

    /// The last error recorded on this view, as owned text. Never empty on a
    /// failed call, and meaningless after a successful one.
    pub fn last_error(&self) -> String {
        // SAFETY: cre_last_error never returns NULL (the header says so) and
        // the text it points at stays valid until the next failing call on
        // this view, which cannot happen while this borrow is held.
        let text = unsafe { CStr::from_ptr(ffi::cre_last_error(self.ptr.as_ptr())) };
        text.to_string_lossy().into_owned()
    }

    pub fn set_page_size(&mut self, width: c_int, height: c_int) -> c_int {
        // SAFETY: two integers and a live view.
        unsafe { ffi::cre_set_page_size(self.ptr.as_ptr(), width, height) }
    }

    pub fn set_dpi(&mut self, dpi: c_int) -> c_int {
        // SAFETY: an integer and a live view.
        unsafe { ffi::cre_set_dpi(self.ptr.as_ptr(), dpi) }
    }

    pub fn set_font_dir(&mut self, path: &CStr) -> c_int {
        // SAFETY: path is NUL terminated and outlives the call, which only
        // reads it.
        unsafe { ffi::cre_set_font_dir(self.ptr.as_ptr(), path.as_ptr()) }
    }

    pub fn fallback_faces(&mut self, buf: &mut [u8], needed: &mut usize) -> c_int {
        // SAFETY: as get_title: the shim writes at most buf.len() bytes and
        // one usize.
        unsafe {
            ffi::cre_fallback_faces(
                self.ptr.as_ptr(),
                buf.as_mut_ptr().cast::<c_char>(),
                buf.len(),
                needed,
            )
        }
    }

    pub fn set_data_dir(&mut self, path: &CStr) -> c_int {
        // SAFETY: as set_font_dir.
        unsafe { ffi::cre_set_data_dir(self.ptr.as_ptr(), path.as_ptr()) }
    }

    pub fn set_cache_dir(&mut self, path: &CStr, megabytes: c_int) -> c_int {
        // SAFETY: as set_font_dir, plus an integer.
        unsafe { ffi::cre_set_cache_dir(self.ptr.as_ptr(), path.as_ptr(), megabytes) }
    }

    pub fn finish_cache(&mut self, opened_from_cache: &mut c_int) -> c_int {
        // SAFETY: a live view and one int the shim writes through.
        unsafe { ffi::cre_finish_cache(self.ptr.as_ptr(), opened_from_cache) }
    }

    pub fn set_document_cache(&mut self, allowed: bool) -> c_int {
        // SAFETY: an integer and a live view.
        unsafe { ffi::cre_set_document_cache(self.ptr.as_ptr(), c_int::from(allowed)) }
    }

    pub fn set_storage_mb(&mut self, megabytes: c_int) -> c_int {
        // SAFETY: an integer and a live view.
        unsafe { ffi::cre_set_storage_mb(self.ptr.as_ptr(), megabytes) }
    }

    pub fn storage_traffic(&mut self, out: &mut ffi::cre_traffic, reset: bool) -> c_int {
        // SAFETY: a live view and one plain struct the shim writes through.
        unsafe { ffi::cre_storage_traffic(self.ptr.as_ptr(), out, c_int::from(reset)) }
    }

    pub fn render_phases(&mut self, out: &mut ffi::cre_phases, reset: bool) -> c_int {
        // SAFETY: a live view and one plain struct the shim writes through.
        unsafe { ffi::cre_render_phases(self.ptr.as_ptr(), out, c_int::from(reset)) }
    }

    pub fn set_font_face(&mut self, face: &CStr, override_book: bool) -> c_int {
        // SAFETY: as set_font_dir, plus an integer.
        unsafe {
            ffi::cre_set_font_face(self.ptr.as_ptr(), face.as_ptr(), c_int::from(override_book))
        }
    }

    pub fn set_font_size(&mut self, px: c_int) -> c_int {
        // SAFETY: an integer and a live view.
        unsafe { ffi::cre_set_font_size(self.ptr.as_ptr(), px) }
    }

    pub fn set_line_spacing(&mut self, percent: c_int) -> c_int {
        // SAFETY: an integer and a live view.
        unsafe { ffi::cre_set_line_spacing(self.ptr.as_ptr(), percent) }
    }

    pub fn set_margins(&mut self, left: c_int, top: c_int, right: c_int, bottom: c_int) -> c_int {
        // SAFETY: four integers and a live view.
        unsafe { ffi::cre_set_margins(self.ptr.as_ptr(), left, top, right, bottom) }
    }

    /// `cre_set_justify`. `None` is the shim's negative value: append no
    /// text-align rule at all and let the book's own alignment stand.
    pub fn set_justify(&mut self, on: Option<bool>) -> c_int {
        let value = match on {
            Some(true) => 1,
            Some(false) => 0,
            None => -1,
        };
        // SAFETY: an integer and a live view.
        unsafe { ffi::cre_set_justify(self.ptr.as_ptr(), value) }
    }

    pub fn set_embedded_styles(&mut self, on: bool) -> c_int {
        // SAFETY: an integer and a live view.
        unsafe { ffi::cre_set_embedded_styles(self.ptr.as_ptr(), c_int::from(on)) }
    }

    pub fn set_font_weight(&mut self, weight: c_int) -> c_int {
        // SAFETY: an integer and a live view.
        unsafe { ffi::cre_set_font_weight(self.ptr.as_ptr(), weight) }
    }

    pub fn set_font_gamma(&mut self, hundredths: c_int) -> c_int {
        // SAFETY: an integer and a live view.
        unsafe { ffi::cre_set_font_gamma(self.ptr.as_ptr(), hundredths) }
    }

    pub fn set_hyphenation_language(&mut self, lang_tag: &CStr) -> c_int {
        // SAFETY: as set_font_dir.
        unsafe { ffi::cre_set_hyphenation_language(self.ptr.as_ptr(), lang_tag.as_ptr()) }
    }

    pub fn open_file(&mut self, path: &CStr) -> c_int {
        // SAFETY: as set_font_dir.
        unsafe { ffi::cre_open_file(self.ptr.as_ptr(), path.as_ptr()) }
    }

    pub fn close(&mut self) -> c_int {
        // SAFETY: a live view.
        unsafe { ffi::cre_close(self.ptr.as_ptr()) }
    }

    pub fn page_count(&mut self, out: &mut c_int) -> c_int {
        // SAFETY: out is a live local of the right type.
        unsafe { ffi::cre_page_count(self.ptr.as_ptr(), out) }
    }

    pub fn position_version(&mut self, out: &mut c_int) -> c_int {
        // SAFETY: out is a live local and the view belongs to this wrapper.
        unsafe { ffi::cre_position_version(self.ptr.as_ptr(), out) }
    }

    pub fn current_page(&mut self, out: &mut c_int) -> c_int {
        // SAFETY: as page_count.
        unsafe { ffi::cre_current_page(self.ptr.as_ptr(), out) }
    }

    pub fn go_to_page(&mut self, page: c_int) -> c_int {
        // SAFETY: an integer and a live view.
        unsafe { ffi::cre_go_to_page(self.ptr.as_ptr(), page) }
    }

    pub fn get_position(&mut self, buf: &mut [u8], needed: &mut usize) -> c_int {
        // SAFETY: the length crossing is the slice's own, so the shim cannot
        // write past it, and it writes UTF-8 or nothing.
        unsafe {
            ffi::cre_get_position(
                self.ptr.as_ptr(),
                buf.as_mut_ptr().cast::<c_char>(),
                buf.len(),
                needed,
            )
        }
    }

    pub fn go_to_position(&mut self, pos: &CStr) -> c_int {
        // SAFETY: as set_font_dir.
        unsafe { ffi::cre_go_to_position(self.ptr.as_ptr(), pos.as_ptr()) }
    }

    pub fn position_page(&mut self, pos: &CStr, out: &mut c_int) -> c_int {
        // SAFETY: a NUL terminated string that is only read, and a live local.
        unsafe { ffi::cre_position_page(self.ptr.as_ptr(), pos.as_ptr(), out) }
    }

    pub fn fit_image(&mut self, path: &std::ffi::CStr, buf: &mut [u8], width: i32, height: i32) -> i32 {
        // SAFETY: the buffer length accompanies its pointer; the shim validates dimensions.
        unsafe { ffi::cre_fit_image(self.ptr.as_ptr(), path.as_ptr(), buf.as_mut_ptr(), buf.len(), width, height) }
    }

    pub fn compare_positions(&mut self, a: &CStr, b: &CStr, out: &mut c_int) -> c_int {
        // SAFETY: both strings are live and NUL terminated; out is writable.
        unsafe { ffi::cre_compare_positions(self.ptr.as_ptr(), a.as_ptr(), b.as_ptr(), out) }
    }

    pub fn position_text(&mut self, pos: &CStr, buf: &mut [u8], needed: &mut usize) -> c_int {
        // SAFETY: as get_position, plus a string that is only read.
        unsafe {
            ffi::cre_position_text(
                self.ptr.as_ptr(),
                pos.as_ptr(),
                buf.as_mut_ptr().cast::<c_char>(),
                buf.len(),
                needed,
            )
        }
    }

    /// `cre_find`. `from` is a NUL terminated position or an empty string,
    /// which is what the shim reads as "from the start of the book" going
    /// forwards and "from the end" going backwards.
    pub fn find(
        &mut self,
        needle: &CStr,
        from: &CStr,
        forward: bool,
        buf: &mut [u8],
        needed: &mut usize,
    ) -> c_int {
        // SAFETY: two NUL terminated strings that are only read, and a buffer
        // whose own length crosses with it.
        unsafe {
            ffi::cre_find(
                self.ptr.as_ptr(),
                needle.as_ptr(),
                from.as_ptr(),
                c_int::from(forward),
                buf.as_mut_ptr().cast::<c_char>(),
                buf.len(),
                needed,
            )
        }
    }

    pub fn percent_read(&mut self, out: &mut c_int) -> c_int {
        // SAFETY: as page_count.
        unsafe { ffi::cre_percent_read(self.ptr.as_ptr(), out) }
    }

    /// `cre_word_at`. Three buffers and three `needed`s, all of them wanted,
    /// gathered into [`WordOut`] so the call reads as a call rather than as
    /// twelve positional arguments. Reader round 7.
    pub fn word_at(&mut self, x: c_int, y: c_int, out: &mut WordOut<'_>) -> c_int {
        // SAFETY: three slices whose own lengths cross with them, and three
        // live locals.
        unsafe {
            ffi::cre_word_at(
                self.ptr.as_ptr(),
                x,
                y,
                out.start.as_mut_ptr().cast::<c_char>(),
                out.start.len(),
                out.start_needed,
                out.end.as_mut_ptr().cast::<c_char>(),
                out.end.len(),
                out.end_needed,
                out.text.as_mut_ptr().cast::<c_char>(),
                out.text.len(),
                out.text_needed,
            )
        }
    }

    /// `cre_select`. `rects` takes FOUR ints per rectangle, so its length is
    /// divided by four here rather than at every call site: a caller that
    /// passed the slice length as the count would be telling the shim it may
    /// write four times as far as it may.
    pub fn select(
        &mut self,
        start: &CStr,
        end: &CStr,
        rects: &mut [c_int],
        count: &mut c_int,
    ) -> c_int {
        // SAFETY: two NUL terminated strings that are only read, a slice whose
        // own length in rectangles crosses with it, and a live local.
        unsafe {
            ffi::cre_select(
                self.ptr.as_ptr(),
                start.as_ptr(),
                end.as_ptr(),
                rects.as_mut_ptr(),
                (rects.len() / 4) as c_int,
                count,
            )
        }
    }

    /// `cre_range_text`.
    pub fn range_text(
        &mut self,
        start: &CStr,
        end: &CStr,
        buf: &mut [u8],
        needed: &mut usize,
    ) -> c_int {
        // SAFETY: as position_text, with a second string.
        unsafe {
            ffi::cre_range_text(
                self.ptr.as_ptr(),
                start.as_ptr(),
                end.as_ptr(),
                buf.as_mut_ptr().cast::<c_char>(),
                buf.len(),
                needed,
            )
        }
    }

    /// `cre_link_at`. ONE buffer, holding a record of NUL separated fields:
    /// `crengine_shim.h` has the layout and `crengine::Link` is what parses
    /// it. Reader round 12.
    pub fn link_at(
        &mut self,
        x: c_int,
        y: c_int,
        buf: &mut [u8],
        needed: &mut usize,
    ) -> c_int {
        // SAFETY: one slice whose own length crosses with it, and a live
        // local.
        unsafe {
            ffi::cre_link_at(
                self.ptr.as_ptr(),
                x,
                y,
                buf.as_mut_ptr().cast::<c_char>(),
                buf.len(),
                needed,
            )
        }
    }

    /// `cre_go_to_link`.
    pub fn go_to_link(&mut self, href: &CStr) -> c_int {
        // SAFETY: a NUL terminated string that is only read.
        unsafe { ffi::cre_go_to_link(self.ptr.as_ptr(), href.as_ptr()) }
    }

    /// `cre_render_page`. The length the shim is given is the slice's, so a
    /// buffer that is too small comes back as `CRE_ERR_ARG` rather than as a
    /// page written over whatever followed it.
    pub fn render_page(
        &mut self,
        buf: &mut [u8],
        width: c_int,
        height: c_int,
        pitch: c_int,
    ) -> c_int {
        // SAFETY: buf.len() is the truth about buf, and the shim checks it
        // against pitch * height before drawing anything.
        unsafe {
            ffi::cre_render_page(
                self.ptr.as_ptr(),
                buf.as_mut_ptr(),
                buf.len(),
                width,
                height,
                pitch,
            )
        }
    }

    /// `cre_cover_image`. The length the shim is given is the slice's own, so
    /// a field bigger than the buffer comes back as `CRE_ERR_ARG` rather than
    /// as a cover written over whatever followed it.
    pub fn cover_image(
        &mut self,
        buf: &mut [u8],
        width: c_int,
        height: c_int,
        pitch: c_int,
        out_width: &mut c_int,
        out_height: &mut c_int,
    ) -> c_int {
        // SAFETY: buf.len() is the truth about buf, and the shim checks it
        // against pitch * height before drawing anything. The two out
        // parameters are live locals of the right type; the shim writes them
        // only on CRE_OK.
        unsafe {
            ffi::cre_cover_image(
                self.ptr.as_ptr(),
                buf.as_mut_ptr(),
                buf.len(),
                width,
                height,
                pitch,
                out_width,
                out_height,
            )
        }
    }

    /// `cre_page_sole_image`. Everything about it is `cover_image`'s, which
    /// is the point: one field, one blit, two callers.
    pub fn page_sole_image(
        &mut self,
        buf: &mut [u8],
        width: c_int,
        height: c_int,
        pitch: c_int,
        out_width: &mut c_int,
        out_height: &mut c_int,
    ) -> c_int {
        // SAFETY: as cover_image.
        unsafe {
            ffi::cre_page_sole_image(
                self.ptr.as_ptr(),
                buf.as_mut_ptr(),
                buf.len(),
                width,
                height,
                pitch,
                out_width,
                out_height,
            )
        }
    }

    /// `cre_page_image_rects`. `out` is four ints a rectangle, so its length
    /// divided by four is the room the shim is told it has.
    pub fn page_image_rects(&mut self, out: &mut [c_int], count: &mut c_int) -> c_int {
        let max = (out.len() / 4) as c_int;
        // SAFETY: as page_sole_image. The shim writes at most `max * 4` ints
        // and `max` is derived from the slice's own length.
        unsafe { ffi::cre_page_image_rects(self.ptr.as_ptr(), out.as_mut_ptr(), max, count) }
    }

    /// `cre_inline_borders`.
    pub fn inline_borders(&mut self, out: &mut c_int) -> c_int {
        // SAFETY: as page_count.
        unsafe { ffi::cre_inline_borders(self.ptr.as_ptr(), out) }
    }

    pub fn toc_count(&mut self, out: &mut c_int) -> c_int {
        // SAFETY: as page_count.
        unsafe { ffi::cre_toc_count(self.ptr.as_ptr(), out) }
    }

    /// One flattened table of contents entry. Every out parameter is wanted,
    /// so none of the header's optional NULLs is passed.
    pub fn toc_entry(&mut self, index: c_int, entry: &mut TocOut<'_>) -> c_int {
        // SAFETY: five live locals and two slices whose own lengths cross with
        // them.
        unsafe {
            ffi::cre_toc_entry(
                self.ptr.as_ptr(),
                index,
                entry.depth,
                entry.title.as_mut_ptr().cast::<c_char>(),
                entry.title.len(),
                entry.title_needed,
                entry.page,
                entry.pos.as_mut_ptr().cast::<c_char>(),
                entry.pos.len(),
                entry.pos_needed,
            )
        }
    }

    pub fn get_title(&mut self, buf: &mut [u8], needed: &mut usize) -> c_int {
        // SAFETY: as get_position.
        unsafe {
            ffi::cre_get_title(
                self.ptr.as_ptr(),
                buf.as_mut_ptr().cast::<c_char>(),
                buf.len(),
                needed,
            )
        }
    }

    pub fn get_author(&mut self, buf: &mut [u8], needed: &mut usize) -> c_int {
        // SAFETY: as get_position.
        unsafe {
            ffi::cre_get_author(
                self.ptr.as_ptr(),
                buf.as_mut_ptr().cast::<c_char>(),
                buf.len(),
                needed,
            )
        }
    }

    pub fn get_language(&mut self, buf: &mut [u8], needed: &mut usize) -> c_int {
        // SAFETY: as get_position.
        unsafe {
            ffi::cre_get_language(
                self.ptr.as_ptr(),
                buf.as_mut_ptr().cast::<c_char>(),
                buf.len(),
                needed,
            )
        }
    }

    pub fn get_description(&mut self, buf: &mut [u8], needed: &mut usize) -> c_int {
        // SAFETY: as get_position.
        unsafe {
            ffi::cre_get_description(
                self.ptr.as_ptr(),
                buf.as_mut_ptr().cast::<c_char>(),
                buf.len(),
                needed,
            )
        }
    }

    pub fn page_list_count(&mut self, out: &mut c_int) -> c_int {
        // SAFETY: as page_count.
        unsafe { ffi::cre_page_list_count(self.ptr.as_ptr(), out) }
    }

    /// One page list entry. Every out parameter is wanted, so none of the
    /// header's optional NULLs is passed.
    pub fn page_list_entry(&mut self, index: c_int, entry: &mut PageOut<'_>) -> c_int {
        // SAFETY: four live locals and two slices whose own lengths cross with
        // them.
        unsafe {
            ffi::cre_page_list_entry(
                self.ptr.as_ptr(),
                index,
                entry.label.as_mut_ptr().cast::<c_char>(),
                entry.label.len(),
                entry.label_needed,
                entry.page,
                entry.pos.as_mut_ptr().cast::<c_char>(),
                entry.pos.len(),
                entry.pos_needed,
            )
        }
    }
}

impl Drop for View {
    fn drop(&mut self) {
        // SAFETY: the pointer is live and this is the only place it is freed,
        // so it cannot be freed twice. cre_destroy cannot fail and takes the
        // process wide font manager down with it when the last view goes.
        unsafe { ffi::cre_destroy(self.ptr.as_ptr()) }
    }
}

/// The out parameters of one `cre_word_at` call, gathered for `TocOut`'s own
/// reason: twelve positional arguments is a call nobody can read and a call
/// site where two buffers can be swapped without the compiler noticing.
pub struct WordOut<'a> {
    pub start: &'a mut [u8],
    pub start_needed: &'a mut usize,
    pub end: &'a mut [u8],
    pub end_needed: &'a mut usize,
    pub text: &'a mut [u8],
    pub text_needed: &'a mut usize,
}

/// The out parameters of one `cre_toc_entry` call, gathered so the call has a
/// readable shape rather than ten positional arguments.
pub struct TocOut<'a> {
    pub depth: &'a mut c_int,
    pub page: &'a mut c_int,
    pub title: &'a mut [u8],
    pub title_needed: &'a mut usize,
    pub pos: &'a mut [u8],
    pub pos_needed: &'a mut usize,
}

/// The out parameters of one `cre_page_list_entry` call, gathered for
/// `TocOut`'s own reason.
pub struct PageOut<'a> {
    pub page: &'a mut c_int,
    pub label: &'a mut [u8],
    pub label_needed: &'a mut usize,
    pub pos: &'a mut [u8],
    pub pos_needed: &'a mut usize,
}

/// `cre_engine_version`. Needs no view, so it can be asked before one exists.
pub fn engine_version(buf: &mut [u8], needed: &mut usize) -> c_int {
    // SAFETY: the slice's own length crosses with it.
    unsafe {
        ffi::cre_engine_version(buf.as_mut_ptr().cast::<c_char>(), buf.len(), needed)
    }
}

/// The error left by a call that had no view to put it on, `cre_create`'s own
/// failure among them.
pub fn global_last_error() -> String {
    // SAFETY: the header allows NULL here and promises a non NULL result. The
    // text is static storage in the shim and is only replaced by another
    // failing call.
    let text = unsafe { CStr::from_ptr(ffi::cre_last_error(std::ptr::null())) };
    text.to_string_lossy().into_owned()
}
