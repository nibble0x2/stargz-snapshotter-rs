//! eStargz format parsing
//!
//! This module handles parsing the eStargz Table of Contents (TOC)
//! and provides access to file metadata within stargz layers.

mod toc;
mod reader;

pub use toc::*;
pub use reader::*;
