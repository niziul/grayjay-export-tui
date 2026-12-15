//! Writes the synthetic export used by `docs/demo.tape`.
//!
//! Usage:
//!     cargo run --example demo_export -- /tmp/grayjay-demo/export.zip
//!
//! Keeping the demo archive generated means the repository never ships a real
//! Grayjay export.

use std::{env, path::PathBuf};

use color_eyre::eyre::{Result, eyre};

#[path = "common/demo_archive.rs"]
mod demo_archive;

fn main() -> Result<()> {
    let path = env::args()
        .nth(1)
        .map(PathBuf::from)
        .ok_or_else(|| eyre!("usage: demo_export <output.zip>"))?;
    demo_archive::demo_archive().save(&path)?;
    println!("wrote {}", path.display());
    Ok(())
}
