//! Local cache management
//!
//! This module handles caching of fetched file chunks to reduce
//! network requests for frequently accessed files.

mod store;
mod memory;

pub use store::*;
pub use memory::*;
