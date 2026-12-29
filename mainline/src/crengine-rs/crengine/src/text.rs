//! Strings across the wall, in both directions.
//!
//! Going in: Rust strings and paths are not NUL terminated and C insists, so
//! everything is copied into a `CString` first. A path with a NUL byte in it
//! is an error rather than a truncation.
//!
//! Coming out: the header's rule is that a short buffer writes nothing,
//! returns `CRE_ERR_RANGE` and sets `needed` to the byte count including the
//! terminator. So every read here asks once with a buffer big enough for the
//! ordinary case and, if that was not enough, asks again with exactly what the
//! shim said it wanted. No caller ever has to think about buffer sizes, and
//! nothing is silently cut short.

use std::ffi::CString;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;

use crengine_sys as sys;
use crengine_sys::View;

use crate::error::{Error, ErrorKind, Result};

/// The first ask. 512 bytes holds every title, language and xpointer this
/// engine has produced on the test book; a paragraph of text is what usually
/// needs the second ask, and gets it.
const FIRST_ASK: usize = 512;

/// A path, as C wants it. Paths are bytes on Linux, so this does not require
/// them to be UTF-8: only that they carry no NUL.
pub(crate) fn c_path(op: &'static str, path: &Path) -> Result<CString> {
    CString::new(path.as_os_str().as_bytes()).map_err(|_| {
        Error::here(
            op,
            ErrorKind::NulByte,
            format!("the path {} has a NUL byte in it", path.display()),
        )
    })
}

/// A string, as C wants it.
pub(crate) fn c_str(op: &'static str, what: &str, s: &str) -> Result<CString> {
    CString::new(s).map_err(|_| {
        Error::here(
            op,
            ErrorKind::NulByte,
            format!("the {what} has a NUL byte in it: {s:?}"),
        )
    })
}

/// Read a NUL terminated UTF-8 string out of a buffer the shim just wrote.
pub(crate) fn decode(op: &'static str, buf: &[u8]) -> Result<String> {
    let end = buf.iter().position(|b| *b == 0).ok_or_else(|| {
        Error::here(
            op,
            ErrorKind::Internal,
            "the shim filled the buffer and left no terminator",
        )
    })?;
    match std::str::from_utf8(&buf[..end]) {
        Ok(s) => Ok(s.to_string()),
        Err(e) => Err(Error::here(
            op,
            ErrorKind::NotUtf8,
            format!("the shim wrote bytes that are not UTF-8: {e}"),
        )),
    }
}

/// Call a shim function that writes a string, growing the buffer once if the
/// shim says it must.
pub(crate) fn out_string<F>(op: &'static str, view: &mut View, mut call: F) -> Result<String>
where
    F: FnMut(&mut View, &mut [u8], &mut usize) -> i32,
{
    let mut small = [0u8; FIRST_ASK];
    let mut needed = 0usize;
    let rc = call(view, &mut small, &mut needed);
    if rc == sys::CRE_OK {
        return decode(op, &small);
    }
    if rc != sys::CRE_ERR_RANGE {
        return Err(Error::shim(op, rc, view.last_error()));
    }
    if needed == 0 {
        return Err(Error::here(
            op,
            ErrorKind::Internal,
            "the shim asked for a bigger buffer without saying how big",
        ));
    }
    // Exactly what it asked for. No cap: the shim's own number is the truth
    // about the string, and a cap here would turn a long paragraph into a
    // failure for no reason anybody could act on.
    let mut big = vec![0u8; needed];
    let rc = call(view, &mut big, &mut needed);
    if rc != sys::CRE_OK {
        return Err(Error::shim(op, rc, view.last_error()));
    }
    decode(op, &big)
}

/// Call a shim function that writes a RECORD of NUL separated fields, and hand
/// back the fields.
///
/// `out_string`'s twin, and it cannot be `out_string`: that one decodes up to
/// the FIRST NUL, which for a record is the first field and nothing else. The
/// count of bytes the shim reports is what says where the record ends, and the
/// last of them is the last field's own terminator.
pub(crate) fn out_fields<F>(op: &'static str, view: &mut View, mut call: F) -> Result<Vec<String>>
where
    F: FnMut(&mut View, &mut [u8], &mut usize) -> i32,
{
    let mut small = [0u8; FIRST_ASK];
    let mut needed = 0usize;
    let rc = call(view, &mut small, &mut needed);
    if rc == sys::CRE_OK {
        return fields(op, &small, needed);
    }
    if rc != sys::CRE_ERR_RANGE {
        return Err(Error::shim(op, rc, view.last_error()));
    }
    if needed == 0 {
        return Err(Error::here(
            op,
            ErrorKind::Internal,
            "the shim asked for a bigger buffer without saying how big",
        ));
    }
    let mut big = vec![0u8; needed];
    let rc = call(view, &mut big, &mut needed);
    if rc != sys::CRE_OK {
        return Err(Error::shim(op, rc, view.last_error()));
    }
    fields(op, &big, needed)
}

/// Split a record the shim just wrote into its fields.
fn fields(op: &'static str, buf: &[u8], len: usize) -> Result<Vec<String>> {
    if len == 0 || len > buf.len() {
        return Err(Error::here(
            op,
            ErrorKind::Internal,
            format!("the shim wrote a record of {len} bytes into {} of buffer", buf.len()),
        ));
    }
    if buf[len - 1] != 0 {
        return Err(Error::here(
            op,
            ErrorKind::Internal,
            "the shim's record does not end with a terminator",
        ));
    }
    let mut out = Vec::new();
    for field in buf[..len - 1].split(|b| *b == 0) {
        match std::str::from_utf8(field) {
            Ok(s) => out.push(s.to_string()),
            Err(e) => {
                return Err(Error::here(
                    op,
                    ErrorKind::NotUtf8,
                    format!("the shim wrote bytes that are not UTF-8: {e}"),
                ))
            }
        }
    }
    Ok(out)
}

/// The engine's version, which needs no view and so cannot use the above.
pub(crate) fn engine_version_string() -> Result<String> {
    const OP: &str = "cre_engine_version";
    let mut small = [0u8; 64];
    let mut needed = 0usize;
    let rc = sys::engine_version(&mut small, &mut needed);
    if rc == sys::CRE_OK {
        return decode(OP, &small);
    }
    if rc != sys::CRE_ERR_RANGE || needed == 0 {
        return Err(Error::shim(OP, rc, sys::global_last_error()));
    }
    let mut big = vec![0u8; needed];
    let rc = sys::engine_version(&mut big, &mut needed);
    if rc != sys::CRE_OK {
        return Err(Error::shim(OP, rc, sys::global_last_error()));
    }
    decode(OP, &big)
}
