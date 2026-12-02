use std::{env, path::Path};

use anyhow::{Context, Result, ensure};

fn main() -> Result<()> {
    let mut args = env::args_os().skip(1);
    let output = args
        .next()
        .context("Usage: retroport-catalogue OUTPUT_DIRECTORY")?;
    ensure!(
        args.next().is_none(),
        "Usage: retroport-catalogue OUTPUT_DIRECTORY"
    );
    let output = Path::new(&output);
    retroport_catalogue::generate(Path::new("games"), output)?;
    println!("Wrote {}", output.join("v1/catalog.json").display());
    Ok(())
}
