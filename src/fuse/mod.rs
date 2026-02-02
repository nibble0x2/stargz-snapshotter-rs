//! FUSE filesystem implementation
//!
//! This module provides a FUSE filesystem that serves files from
//! eStargz layers, fetching content on-demand.
//!
//! Requires macFUSE on macOS or libfuse on Linux:
//! - macOS: `brew install macfuse` then approve in System Settings
//! - Linux: `apt install libfuse-dev` or `dnf install fuse-devel`
//!
//! Enable with the `fuse` feature in Cargo.toml:
//! ```toml
//! [dependencies]
//! stargz-snapshotter = { version = "*", features = ["fuse"] }
//! ```

#[cfg(feature = "fuse")]
mod filesystem;

#[cfg(feature = "fuse")]
pub use filesystem::*;

#[cfg(not(feature = "fuse"))]
mod stub;

#[cfg(not(feature = "fuse"))]
pub use stub::*;
