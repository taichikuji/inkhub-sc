//! One error type, carrying the shim's own code and the shim's own words.
//!
//! Nothing here panics and nothing here guesses. Every call that can fail
//! returns [`Result`], and a failure says which C function refused, what it
//! refused with, and what it said about it, because a reader debugging a book
//! that will not open on a device has nothing else to go on.

use std::fmt;

use crengine_sys as sys;

/// The result of anything in this crate that talks to the engine.
pub type Result<T> = std::result::Result<T, Error>;

/// What went wrong, in the shim's terms where the shim is the one that
/// refused, and in this crate's terms where it never got that far.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum ErrorKind {
    /// `CRE_ERR_ARG`: a null pointer, or a value out of range.
    Arg,
    /// `CRE_ERR_STATE`: no document open, or one is already open.
    State,
    /// `CRE_ERR_IO`: the file, font or data directory would not read.
    Io,
    /// `CRE_ERR_FORMAT`: the engine refused the document.
    Format,
    /// `CRE_ERR_RANGE`: a buffer was too small. Callers of this crate should
    /// never see it: the string reads grow their buffer and ask again.
    Range,
    /// `CRE_ERR_NOTFOUND`: no such page, entry, position or dictionary.
    NotFound,
    /// `CRE_ERR_INTERNAL`: the engine threw, or failed without saying why.
    Internal,
    /// `CRE_ERR_NO_COVER`: the book carries no cover image. Callers of
    /// [`crate::Document::cover`] never see it, because it is that method's
    /// `Ok(None)`; it is here so the code cannot be mapped onto some other
    /// meaning if it ever escapes another call.
    NoCover,
    /// `CRE_ERR_NOT_ONE_IMAGE`: this page is not one image on its own.
    /// Callers of [`crate::Document::page_sole_image`] never see it, because
    /// it is that method's `Ok(None)`; it is here so the code cannot be mapped
    /// onto some other meaning if it ever escapes another call.
    NotOneImage,
    /// A code the header does not define. Kept so a future shim cannot be
    /// silently mapped onto the wrong meaning.
    Unknown,
    /// An engine already exists in this process. See [`crate::Engine`]: the
    /// font manager and the hyphenation dictionaries are process globals, so
    /// there is one engine and no more.
    Busy,
    /// A path or a string had a NUL byte in it, so it cannot cross into C.
    NulByte,
    /// The shim handed back bytes that are not UTF-8, against its own rule.
    NotUtf8,
    /// The buffer this crate was given cannot hold the page it was asked for.
    /// Checked here, before the call, which is why a short buffer is an error
    /// and not a corrupted heap.
    Buffer,
}

impl ErrorKind {
    fn from_code(code: i32) -> ErrorKind {
        match code {
            sys::CRE_ERR_ARG => ErrorKind::Arg,
            sys::CRE_ERR_STATE => ErrorKind::State,
            sys::CRE_ERR_IO => ErrorKind::Io,
            sys::CRE_ERR_FORMAT => ErrorKind::Format,
            sys::CRE_ERR_RANGE => ErrorKind::Range,
            sys::CRE_ERR_NOTFOUND => ErrorKind::NotFound,
            sys::CRE_ERR_INTERNAL => ErrorKind::Internal,
            sys::CRE_ERR_NO_COVER => ErrorKind::NoCover,
            sys::CRE_ERR_NOT_ONE_IMAGE => ErrorKind::NotOneImage,
            _ => ErrorKind::Unknown,
        }
    }

    fn code_name(self) -> &'static str {
        match self {
            ErrorKind::Arg => "CRE_ERR_ARG",
            ErrorKind::State => "CRE_ERR_STATE",
            ErrorKind::Io => "CRE_ERR_IO",
            ErrorKind::Format => "CRE_ERR_FORMAT",
            ErrorKind::Range => "CRE_ERR_RANGE",
            ErrorKind::NotFound => "CRE_ERR_NOTFOUND",
            ErrorKind::Internal => "CRE_ERR_INTERNAL",
            ErrorKind::NoCover => "CRE_ERR_NO_COVER",
            ErrorKind::NotOneImage => "CRE_ERR_NOT_ONE_IMAGE",
            ErrorKind::Unknown => "an undefined code",
            ErrorKind::Busy => "an engine is already open",
            ErrorKind::NulByte => "a NUL byte in a string",
            ErrorKind::NotUtf8 => "not UTF-8",
            ErrorKind::Buffer => "the buffer is the wrong size",
        }
    }
}

/// A failure, and everything known about it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error {
    op: &'static str,
    kind: ErrorKind,
    code: Option<i32>,
    message: String,
}

impl Error {
    /// A failure the shim reported, with its code and `cre_last_error` text.
    pub(crate) fn shim(op: &'static str, code: i32, message: String) -> Error {
        Error {
            op,
            kind: ErrorKind::from_code(code),
            code: Some(code),
            message,
        }
    }

    /// A failure raised on this side of the wall, which therefore has no code.
    pub(crate) fn here(op: &'static str, kind: ErrorKind, message: impl Into<String>) -> Error {
        Error {
            op,
            kind,
            code: None,
            message: message.into(),
        }
    }

    /// The C function, or the method, that refused.
    pub fn operation(&self) -> &'static str {
        self.op
    }

    /// What kind of refusal it was.
    pub fn kind(&self) -> ErrorKind {
        self.kind
    }

    /// The shim's own code, when the shim is the one that refused. `None` for
    /// a failure this crate raised before crossing.
    pub fn code(&self) -> Option<i32> {
        self.code
    }

    /// The text, which for a shim failure is what `cre_last_error` said.
    pub fn message(&self) -> &str {
        &self.message
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.code {
            Some(code) => write!(
                f,
                "{}: {} ({}, {})",
                self.op,
                self.message,
                self.kind.code_name(),
                code
            ),
            None => write!(f, "{}: {}", self.op, self.message),
        }
    }
}

impl std::error::Error for Error {}
