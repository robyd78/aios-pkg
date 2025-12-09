use std::io;
use std::path::PathBuf;

use clap::Parser;

mod app;
mod appimage;
mod deb;
mod desktop;
mod flatpak;
mod install;
mod ui; // <-- this makes crate::desktop exist // <-- add this
mod model;
mod tarball;
mod wine;

/// CLI: aios-pkg [file.deb]
#[derive(Parser, Debug)]
#[command(name = "aios-pkg")]
struct Args {
    /// Optional: local .deb file. If omitted, run in "package by name" mode.
    file: Option<PathBuf>,
}

fn main() -> Result<(), io::Error> {
    let args = Args::parse();

    if let Err(err) = ui::run(args.file) {
        eprintln!("error: {err}");
    }

    Ok(())
}
