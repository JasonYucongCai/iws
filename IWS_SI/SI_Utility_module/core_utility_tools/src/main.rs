use std::path::PathBuf;

use anyhow::Result;
use clap::{Parser, Subcommand};
use iws_si_core_utility::{inspect, verify};

#[derive(Parser)]
#[command(
    name = "iws_si_core_utility",
    about = "Read-only SI corpus diagnostics"
)]
struct Arguments {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    Info {
        #[arg(long)]
        database: PathBuf,
    },
    Verify {
        #[arg(long)]
        database: PathBuf,
    },
}

fn main() -> Result<()> {
    match Arguments::parse().command {
        Command::Info { database } => {
            println!("{}", serde_json::to_string_pretty(&inspect(&database)?)?)
        }
        Command::Verify { database } => {
            println!("{}", serde_json::to_string_pretty(&verify(&database)?)?)
        }
    }
    Ok(())
}
