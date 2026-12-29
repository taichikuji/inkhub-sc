//! Shared monotonic diagnostics, implemented by the Linux platform adapter.
pub use inkhub_platform_linux::log::{line, monotonic};

#[macro_export]
macro_rules! say {
    ($($arg:tt)*) => {
        eprintln!("{} {}", $crate::log::line(), format_args!($($arg)*))
    };
}
