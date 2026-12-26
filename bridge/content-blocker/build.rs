// SPDX-License-Identifier: GPL-3.0-only

//! Generates the content blocker this crate compiles: Ladybird's own source with its C symbols renamed, followed by
//! `src/snapshot.rs`, which needs the private fields of the engine it declares.

use std::error::Error;
use std::path::{Path, PathBuf};
use std::{env, fs};

const UPSTREAM: &str = "../../vendor/ladybird/Libraries/LibFetch/Rust";

fn main() -> Result<(), Box<dyn Error>> {
    let manifest = PathBuf::from(env::var("CARGO_MANIFEST_DIR")?);
    let out = PathBuf::from(env::var("OUT_DIR")?);
    let upstream = manifest.join(UPSTREAM);
    let source = upstream.join("src/content_blocker.rs");
    let snapshot = manifest.join("src/snapshot.rs");
    let bindings = upstream.join("content_blocker_cbindgen.toml");
    for path in [&source, &snapshot, &bindings] {
        println!("cargo:rerun-if-changed={}", path.display());
    }

    let code = fs::read_to_string(source)?;
    let (code, _) = code
        .split_once("#[cfg(test)]\nmod tests")
        .ok_or("Ladybird's content blocker no longer ends in its tests")?;
    let generated = out.join("content_blocker.rs");
    fs::write(
        &generated,
        code.replace("rust_content_blocker_", "elaris_content_blocker_") + &fs::read_to_string(snapshot)?,
    )?;
    ladybird_build_support::generate_ffi_header_strict(
        cbindgen::Config::from_file(bindings)?,
        &[generated],
        &out,
        Path::new("ElarisContentBlockerFFI.h"),
    );
    Ok(())
}
