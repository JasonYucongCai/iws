use std::path::PathBuf;

use anyhow::Result;
use clap::{Parser, Subcommand};
use iws_si_ai_adjustment_write::{append_run, set_section};

#[derive(Parser)]
#[command(
    name = "iws_si_ai_adjustment_write",
    about = "Explicit, history-preserving SI entry updates"
)]
struct Arguments {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    Set {
        #[arg(long)]
        database: PathBuf,
        #[arg(long)]
        id: String,
        #[arg(long)]
        section: String,
        #[arg(long)]
        from: PathBuf,
    },
    AppendRun {
        #[arg(long)]
        database: PathBuf,
        #[arg(long)]
        id: String,
        #[arg(long)]
        run_id: String,
        #[arg(long)]
        from: PathBuf,
    },
}

fn main() -> Result<()> {
    match Arguments::parse().command {
        Command::Set {
            database,
            id,
            section,
            from,
        } => {
            let content = std::fs::read_to_string(from)?;
            let result = set_section(&database, &id, &section, &content)?;
            println!("{}", serde_json::to_string_pretty(&result)?);
        }
        Command::AppendRun {
            database,
            id,
            run_id,
            from,
        } => {
            let summary = std::fs::read_to_string(from)?;
            let result = append_run(&database, &id, &run_id, &summary)?;
            println!("{}", serde_json::to_string_pretty(&result)?);
        }
    }
    Ok(())
}
