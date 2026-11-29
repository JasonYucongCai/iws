use std::path::PathBuf;

use anyhow::Result;
use clap::{Parser, Subcommand};
use iws_si_core_basic::{
    extract_facsimiles, list_entries, open_database, read_entry, read_section, search_entries,
};

#[derive(Parser)]
#[command(
    name = "iws_si_core_basic",
    about = "Path-explicit SI v3.0.9 database reader"
)]
struct Arguments {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    Get {
        #[arg(long)]
        database: PathBuf,
        #[arg(long)]
        id: String,
    },
    Section {
        #[arg(long)]
        database: PathBuf,
        #[arg(long)]
        id: String,
        #[arg(long)]
        label: String,
    },
    List {
        #[arg(long)]
        database: PathBuf,
        #[arg(long, default_value_t = 20)]
        limit: u32,
        #[arg(long, default_value_t = 0)]
        offset: u32,
    },
    Search {
        #[arg(long)]
        database: PathBuf,
        query: String,
        #[arg(long, default_value_t = 20)]
        limit: u32,
    },
    ExtractFacsimiles {
        #[arg(long)]
        database: PathBuf,
        #[arg(long)]
        id: String,
        #[arg(long)]
        output: PathBuf,
    },
}

fn main() -> Result<()> {
    match Arguments::parse().command {
        Command::Get { database, id } => {
            let connection = open_database(&database, false)?;
            println!(
                "{}",
                serde_json::to_string_pretty(&read_entry(&connection, &id)?)?
            );
        }
        Command::Section {
            database,
            id,
            label,
        } => {
            let connection = open_database(&database, false)?;
            println!("{}", read_section(&connection, &id, &label)?);
        }
        Command::List {
            database,
            limit,
            offset,
        } => {
            let connection = open_database(&database, false)?;
            println!(
                "{}",
                serde_json::to_string_pretty(&list_entries(&connection, limit, offset)?)?
            );
        }
        Command::Search {
            database,
            query,
            limit,
        } => {
            let connection = open_database(&database, false)?;
            println!(
                "{}",
                serde_json::to_string_pretty(&search_entries(&connection, &query, limit)?)?
            );
        }
        Command::ExtractFacsimiles {
            database,
            id,
            output,
        } => {
            let connection = open_database(&database, false)?;
            println!(
                "{}",
                serde_json::to_string_pretty(&extract_facsimiles(&connection, &id, &output)?)?
            );
        }
    }
    Ok(())
}
