//! eStargz format parsing
//!
//! This module handles parsing the eStargz Table of Contents (TOC)
//! and provides access to file metadata within stargz layers.

pub mod toc;
pub mod reader;

pub use toc::*;
pub use reader::*;
