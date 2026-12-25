// SPDX-License-Identifier: GPL-3.0-only

//! LibFetch's Rust archive, with a content blocker whose engine other processes can share.
//!
//! A Rust archive carries its own standard library and allocator, so LibFetch can only link one. This crate therefore
//! contains `libfetch_rust` and replaces its archive. See "Filter snapshots" in bridge/README.md.

extern crate libfetch_rust;

#[path = "../../../vendor/ladybird/Libraries/RustPanic.rs"]
mod rust_panic;

mod content_blocker {
    include!(concat!(env!("OUT_DIR"), "/content_blocker.rs"));
}
