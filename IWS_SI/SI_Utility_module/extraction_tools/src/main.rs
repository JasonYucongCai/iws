use std::path::PathBuf;

use anyhow::Result;
use clap::{Parser, Subcommand};
use iws_si_extraction::extract;

#[derive(Parser)]
#[command(
    name = "iws_si_extraction",
    about = "Read-only SI Markdown section extractor"
)]
struct Arguments {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    Markdown { file: PathBuf },
}

fn main() -> Result<()> {
    match Arguments::parse().command {
        Command::Markdown { file } => {
            println!("{}", serde_json::to_string_pretty(&extract(&file)?)?);
        }
    }
    Ok(())
}
