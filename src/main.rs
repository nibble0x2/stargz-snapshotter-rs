//! stargz-snapshotter-rs
//!
//! A Rust implementation of stargz-snapshotter for Podman.
//! Enables lazy-pulling of container images using the eStargz format.

mod cache;
mod estargz;
// mod fuse; // Requires macFUSE: brew install macfuse
mod remote;

fn main() {
    println!("stargz-snapshotter-rs");
    println!("=====================");
    println!();
    println!("This is a work in progress. See README.md for details.");
}
