use std::path::PathBuf;

use anyhow::Result;
use clap::{Parser, Subcommand};
use iws_si_construct::{build_all, default_workspace_root, verify_all};

#[derive(Parser)]
#[command(
    name = "iws-si-construct",
    version,
    about = "Convert GraphRAG source projects into SL v3.0.9 SI SQLite corpora"
)]
struct Arguments {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    BuildAll {
        #[arg(long)]
        database_root: PathBuf,
        #[arg(long)]
        workspace_root: Option<PathBuf>,
        #[arg(long)]
        resume: bool,
    },
    VerifyAll {
        #[arg(long)]
        workspace_root: Option<PathBuf>,
    },
}

fn main() -> Result<()> {
    let arguments = Arguments::parse();
    match arguments.command {
        Command::BuildAll {
            database_root,
            workspace_root,
            resume,
        } => {
            let workspace_root = workspace_root.unwrap_or(default_workspace_root()?);
            let manifest = build_all(&database_root, Some(&workspace_root), resume)?;
            serde_json::to_writer_pretty(std::io::stdout().lock(), &manifest)?;
            println!();
            Ok(())
        }
        Command::VerifyAll { workspace_root } => {
            let workspace_root = workspace_root.unwrap_or(default_workspace_root()?);
            let report = verify_all(Some(&workspace_root))?;
            serde_json::to_writer_pretty(std::io::stdout().lock(), &report)?;
            println!();
            Ok(())
        }
    }
}
