//! Linux adapters. Hardware protocols stay out of application crates.
pub use inkhub_platform as platform;
#[macro_use]
pub mod log;
pub mod mxcfb;
pub mod input;
pub mod wakelock;
pub mod suspend;
#[cfg(feature = "paper-pure")]
pub mod paper_pure;
/// The reMarkable 2 panel, behind the `remarkable2` feature: the board
/// whose timing controller is ours. See the module notes, and the
/// feature note in Cargo.toml for why it is not built into everything.
#[cfg(feature = "remarkable2")]
pub mod swtcon;
