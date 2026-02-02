//! Remote blob fetching
//!
//! This module handles fetching file content from container registries
//! using HTTP range requests.

mod client;
mod registry;

pub use client::*;
pub use registry::*;
