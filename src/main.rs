mod command;
mod shell;

use std::path::PathBuf;

use clap::{Parser, Subcommand};

/// Shipping Instructions (SI), a helper tool for Cargo
#[derive(Parser)]
#[command(arg_required_else_help = true, version)]
struct Cli {
    #[command(subcommand)]
    command: Command,
    /// Path to the manifest file; by default, SI searches for the manifest file in the current directory or any parent directory
    #[arg(global = true, long)]
    manifest_path: Option<PathBuf>,
}

#[derive(Subcommand, Clone)]
enum Command {
    /// Run cargo-update and then update dependencies in the manifest that are behind the versions recorded in the local lock file
    Update,
}

fn main() {
    let args = Cli::parse();
    let manifest_path = args.manifest_path;
    match args.command {
        Command::Update => {
            if let Err(error) = command::update(manifest_path) {
                shell::print_error("Error", error);
                std::process::exit(1)
            }
        },
    }
}
