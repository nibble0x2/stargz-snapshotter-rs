//! Daemon mode for stargz-snapshotter
//!
//! Provides a long-running service that manages layers and serves
//! them via FUSE for container runtimes like Podman.

mod config;
mod layer_manager;
mod server;

pub use config::*;
pub use layer_manager::*;
pub use server::*;
