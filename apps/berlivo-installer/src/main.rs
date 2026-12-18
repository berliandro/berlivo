//! Berlivo's silent, per-user Windows installer.
//!
//! No prompts, no elevation: everything is written under the current user's
//! profile and `HKCU`. See `docs/installer.md` for the build order.

use clap::Parser;

use berlivo_setup::cli::Cli;

fn main() {
    let cli = Cli::parse();
    if let Err(error) = berlivo_setup::run(cli) {
        eprintln!("berlivo-setup: {error:#}");
        std::process::exit(1);
    }
}
