//! Raw FFI over `crengine_shim.h`, the flat C boundary round 1 put on
//! crengine-ng's `LVDocView`.
//!
//! Two modules and nothing else:
//!
//! * [`ffi`], the `extern "C"` declarations, one for one with the header.
//!   `tests/header_matches.rs` fails if the two ever disagree about which
//!   `cre_` functions exist.
//! * [`View`], the handle. It owns the calls, so every raw pointer in this
//!   workspace is in `src/view.rs` and the `crengine` crate on top can forbid
//!   them outright.
//!
//! Nobody wants to use this crate directly. `crengine` is the API.
//!
//! Part of libra2-linux, reader round 2. `docs/reader/round-2-binding.md`.

pub mod ffi;
mod view;

pub use ffi::{
    CRE_ERR_ARG, CRE_ERR_FORMAT, CRE_ERR_INTERNAL, CRE_ERR_IO, CRE_ERR_NOTFOUND, CRE_ERR_NOT_ONE_IMAGE,
    CRE_ERR_NO_COVER,
    CRE_ERR_RANGE, CRE_ERR_STATE, CRE_OK,
};
pub use view::{engine_version, global_last_error, PageOut, TocOut, View, WordOut};

/// The staging prefix this crate was linked against, as `build.rs` was told
/// it. `share/crengine-ng` under it holds the stylesheets and the hyphenation
/// patterns the engine reads at run time, which is why a binary wants to know
/// it: on the bench that is the native prefix in the build volume, and on the
/// device it will be wherever the image puts the data.
pub const PREFIX: &str = env!("CRENGINE_PREFIX");
