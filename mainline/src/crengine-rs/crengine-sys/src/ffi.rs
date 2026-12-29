//! The raw declarations, one for one with `crengine_shim.h`.
//!
//! Hand written, and deliberately not generated: bindgen wants libclang in the
//! build image for a header of fifty functions with no macros, no enums
//! and two plain structs in it. What keeps the two files honest instead is
//! `tests/header_matches.rs`, which reads the header and this file and fails
//! if either names a `cre_` function the other does not.
//!
//! Nothing in here is called from outside this crate. `super::View` owns the
//! calls, so that every raw pointer in the workspace is in one file.
//!
//! `size_t` is `usize`: on every target this repository builds for, and on
//! every Linux ABI, they are the same width, and the shim uses `size_t` only
//! for buffer lengths.

use core::ffi::{c_char, c_int, c_uchar};

/// Success. Every other code is negative.
pub const CRE_OK: c_int = 0;
/// A null pointer, or a value out of range.
pub const CRE_ERR_ARG: c_int = -1;
/// No document open, or one is already open.
pub const CRE_ERR_STATE: c_int = -2;
/// The file, font or data directory would not read.
pub const CRE_ERR_IO: c_int = -3;
/// The engine refused the document.
pub const CRE_ERR_FORMAT: c_int = -4;
/// The caller buffer is too small. The call sets `needed` and writes nothing.
pub const CRE_ERR_RANGE: c_int = -5;
/// No such page, entry, position or dictionary.
pub const CRE_ERR_NOTFOUND: c_int = -6;
/// The engine threw, or failed without saying why.
pub const CRE_ERR_INTERNAL: c_int = -7;
/// The book carries no cover image. `cre_cover_image` only, and not a failure:
/// most plain EPUBs have none.
pub const CRE_ERR_NO_COVER: c_int = -8;

/// This page is not one image on its own. `cre_page_sole_image` only, and not
/// a failure: nearly every page of nearly every book is a text page.
pub const CRE_ERR_NOT_ONE_IMAGE: c_int = -9;

/// An opaque one document view. Created by `cre_create`, freed by
/// `cre_destroy`, and never dereferenced on this side of the wall.
#[repr(C)]
pub struct cre_view {
    _private: [u8; 0],
}

/// What the engine's node storage has compressed, written, read back and
/// decompressed (round 58b). One for one with `cre_traffic` in the header, and
/// the ONE struct that crosses this wall: every other call passes scalars and
/// buffers. `unsigned long long` is `u64` on every target this builds for.
#[repr(C)]
#[derive(Clone, Copy, Default, Debug)]
pub struct cre_traffic {
    pub writes: u64,
    pub write_bytes: u64,
    pub write_us: u64,
    pub reads: u64,
    pub read_bytes: u64,
    pub read_us: u64,
}

/// Where a full render's own time went (round 58b). One for one with
/// `cre_phases` in the header.
#[repr(C)]
#[derive(Clone, Copy, Default, Debug)]
pub struct cre_phases {
    pub renders: u64,
    pub styles_us: u64,
    pub rend_method_us: u64,
    pub format_us: u64,
    pub pages_us: u64,
}

extern "C" {
    pub fn cre_engine_version(buf: *mut c_char, len: usize, needed: *mut usize) -> c_int;

    pub fn cre_create(out: *mut *mut cre_view) -> c_int;
    pub fn cre_destroy(v: *mut cre_view);

    pub fn cre_set_page_size(v: *mut cre_view, width_px: c_int, height_px: c_int) -> c_int;
    pub fn cre_set_dpi(v: *mut cre_view, dpi: c_int) -> c_int;

    pub fn cre_set_font_dir(v: *mut cre_view, path: *const c_char) -> c_int;
    pub fn cre_fallback_faces(
        v: *mut cre_view,
        buf: *mut c_char,
        len: usize,
        needed: *mut usize,
    ) -> c_int;
    pub fn cre_set_data_dir(v: *mut cre_view, path: *const c_char) -> c_int;

    pub fn cre_set_font_face(
        v: *mut cre_view,
        face: *const c_char,
        override_book: c_int,
    ) -> c_int;
    pub fn cre_set_font_size(v: *mut cre_view, px: c_int) -> c_int;
    pub fn cre_set_line_spacing(v: *mut cre_view, percent: c_int) -> c_int;
    pub fn cre_set_margins(
        v: *mut cre_view,
        left: c_int,
        top: c_int,
        right: c_int,
        bottom: c_int,
    ) -> c_int;
    pub fn cre_set_justify(v: *mut cre_view, on: c_int) -> c_int;
    pub fn cre_set_embedded_styles(v: *mut cre_view, on: c_int) -> c_int;
    pub fn cre_set_font_weight(v: *mut cre_view, weight: c_int) -> c_int;
    pub fn cre_set_font_gamma(v: *mut cre_view, hundredths: c_int) -> c_int;
    pub fn cre_set_hyphenation_language(v: *mut cre_view, lang_tag: *const c_char) -> c_int;

    pub fn cre_set_cache_dir(
        v: *mut cre_view,
        path: *const c_char,
        megabytes: c_int,
    ) -> c_int;
    pub fn cre_finish_cache(v: *mut cre_view, opened_from_cache: *mut c_int) -> c_int;
    pub fn cre_set_document_cache(v: *mut cre_view, allowed: c_int) -> c_int;

    pub fn cre_set_storage_mb(v: *mut cre_view, megabytes: c_int) -> c_int;
    pub fn cre_storage_traffic(v: *mut cre_view, out: *mut cre_traffic, reset: c_int) -> c_int;
    pub fn cre_render_phases(v: *mut cre_view, out: *mut cre_phases, reset: c_int) -> c_int;

    pub fn cre_open_file(v: *mut cre_view, path: *const c_char) -> c_int;
    pub fn cre_close(v: *mut cre_view) -> c_int;

    pub fn cre_page_count(v: *mut cre_view, out: *mut c_int) -> c_int;
    pub fn cre_current_page(v: *mut cre_view, out: *mut c_int) -> c_int;
    pub fn cre_position_version(v: *mut cre_view, out: *mut c_int) -> c_int;
    pub fn cre_go_to_page(v: *mut cre_view, page: c_int) -> c_int;

    pub fn cre_get_position(v: *mut cre_view, buf: *mut c_char, len: usize, needed: *mut usize)
        -> c_int;
    pub fn cre_go_to_position(v: *mut cre_view, pos: *const c_char) -> c_int;
    pub fn cre_position_page(v: *mut cre_view, pos: *const c_char, out: *mut c_int) -> c_int;
    pub fn cre_fit_image(v: *mut cre_view, path: *const c_char, buf: *mut u8, len: usize, width: c_int, height: c_int) -> c_int;
    pub fn cre_compare_positions(v: *mut cre_view, a: *const c_char, b: *const c_char, out: *mut c_int) -> c_int;
    pub fn cre_position_text(
        v: *mut cre_view,
        pos: *const c_char,
        buf: *mut c_char,
        len: usize,
        needed: *mut usize,
    ) -> c_int;
    pub fn cre_find(
        v: *mut cre_view,
        needle: *const c_char,
        from_position: *const c_char,
        forward: c_int,
        pos: *mut c_char,
        len: usize,
        needed: *mut usize,
    ) -> c_int;
    pub fn cre_percent_read(v: *mut cre_view, out: *mut c_int) -> c_int;

    #[allow(clippy::too_many_arguments)]
    pub fn cre_word_at(
        v: *mut cre_view,
        x: c_int,
        y: c_int,
        start: *mut c_char,
        start_len: usize,
        start_needed: *mut usize,
        end: *mut c_char,
        end_len: usize,
        end_needed: *mut usize,
        text: *mut c_char,
        text_len: usize,
        text_needed: *mut usize,
    ) -> c_int;
    pub fn cre_select(
        v: *mut cre_view,
        start: *const c_char,
        end: *const c_char,
        rects: *mut c_int,
        max_rects: c_int,
        count: *mut c_int,
    ) -> c_int;
    pub fn cre_range_text(
        v: *mut cre_view,
        start: *const c_char,
        end: *const c_char,
        buf: *mut c_char,
        len: usize,
        needed: *mut usize,
    ) -> c_int;

    pub fn cre_link_at(
        v: *mut cre_view,
        x: c_int,
        y: c_int,
        buf: *mut c_char,
        len: usize,
        needed: *mut usize,
    ) -> c_int;
    pub fn cre_go_to_link(v: *mut cre_view, href: *const c_char) -> c_int;

    pub fn cre_render_page(
        v: *mut cre_view,
        buf: *mut c_uchar,
        len: usize,
        width: c_int,
        height: c_int,
        pitch: c_int,
    ) -> c_int;

    #[allow(clippy::too_many_arguments)]
    pub fn cre_cover_image(
        v: *mut cre_view,
        buf: *mut c_uchar,
        len: usize,
        width: c_int,
        height: c_int,
        pitch: c_int,
        out_width: *mut c_int,
        out_height: *mut c_int,
    ) -> c_int;

    #[allow(clippy::too_many_arguments)]
    pub fn cre_page_sole_image(
        v: *mut cre_view,
        buf: *mut c_uchar,
        len: usize,
        width: c_int,
        height: c_int,
        pitch: c_int,
        out_width: *mut c_int,
        out_height: *mut c_int,
    ) -> c_int;

    pub fn cre_page_image_rects(
        v: *mut cre_view,
        out: *mut c_int,
        max: c_int,
        count: *mut c_int,
    ) -> c_int;

    pub fn cre_inline_borders(v: *mut cre_view, out: *mut c_int) -> c_int;

    pub fn cre_toc_count(v: *mut cre_view, out: *mut c_int) -> c_int;
    #[allow(clippy::too_many_arguments)]
    pub fn cre_toc_entry(
        v: *mut cre_view,
        index: c_int,
        depth: *mut c_int,
        title: *mut c_char,
        title_len: usize,
        title_needed: *mut usize,
        page: *mut c_int,
        pos: *mut c_char,
        pos_len: usize,
        pos_needed: *mut usize,
    ) -> c_int;

    pub fn cre_get_title(v: *mut cre_view, buf: *mut c_char, len: usize, needed: *mut usize)
        -> c_int;
    pub fn cre_get_author(v: *mut cre_view, buf: *mut c_char, len: usize, needed: *mut usize)
        -> c_int;
    pub fn cre_get_language(v: *mut cre_view, buf: *mut c_char, len: usize, needed: *mut usize)
        -> c_int;
    pub fn cre_get_description(
        v: *mut cre_view,
        buf: *mut c_char,
        len: usize,
        needed: *mut usize,
    ) -> c_int;

    pub fn cre_page_list_count(v: *mut cre_view, out: *mut c_int) -> c_int;
    #[allow(clippy::too_many_arguments)]
    pub fn cre_page_list_entry(
        v: *mut cre_view,
        index: c_int,
        label: *mut c_char,
        label_len: usize,
        label_needed: *mut usize,
        page: *mut c_int,
        pos: *mut c_char,
        pos_len: usize,
        pos_needed: *mut usize,
    ) -> c_int;

    pub fn cre_last_error(v: *const cre_view) -> *const c_char;
}
