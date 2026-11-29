use std::io;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use iws_si_system_core::{FileMap, ToolRequest, initialize_map};
use serde_json::json;

#[derive(Parser)]
#[command(name = "iws-si-system", about = "Persistent SI file-map router")]
struct Arguments {
    #[arg(long, global = true)]
    map: Option<PathBuf>,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    InitMap {
        #[arg(long)]
        database_root: PathBuf,
        #[arg(long)]
        tool_root: PathBuf,
    },
    Databases,
    Tools,
    SetDatabase {
        #[arg(long)]
        key: String,
        #[arg(long)]
        path: PathBuf,
    },
    SetTool {
        #[arg(long)]
        key: String,
        #[arg(long)]
        path: PathBuf,
    },
    Call {
        #[arg(long)]
        tool: String,
        #[arg(long)]
        database_key: Option<String>,
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        args: Vec<String>,
    },
    Serve,
}

fn default_map_path() -> PathBuf {
    if let Some(path) = std::env::var_os("IWS_SI_FILE_MAP") {
        return PathBuf::from(path);
    }
    if let Ok(executable) = std::env::current_exe()
        && let Some(bin_dir) = executable.parent()
    {
        let candidate = bin_dir.join("..").join("file_map_sql.sqlite");
        if candidate.exists() {
            return candidate;
        }
    }
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../runtime/file_map_sql.sqlite")
}

fn print_json(value: &impl serde::Serialize) -> Result<()> {
    serde_json::to_writer_pretty(io::stdout().lock(), value)?;
    println!();
    Ok(())
}

fn run() -> Result<()> {
    let arguments = Arguments::parse();
    let map_path = arguments.map.unwrap_or_else(default_map_path);
    match arguments.command {
        Command::InitMap {
            database_root,
            tool_root,
        } => {
            let map = initialize_map(&map_path, &database_root, &tool_root)?;
            print_json(&json!({
                "status": "initialized",
                "file_map": map.path(),
                "databases": map.databases()?.len(),
                "tools": map.tools()?.len(),
            }))
        }
        Command::Databases => print_json(&FileMap::open(map_path)?.databases()?),
        Command::Tools => print_json(&FileMap::open(map_path)?.tools()?),
        Command::SetDatabase { key, path } => {
            let map = FileMap::open(map_path)?;
            map.update_database_path(&key, &path)?;
            print_json(
                &json!({ "status": "updated", "database_key": key, "path": map.database_path(&key)? }),
            )
        }
        Command::SetTool { key, path } => {
            let map = FileMap::open(map_path)?;
            map.update_tool_path(&key, &path)?;
            print_json(&json!({ "status": "updated", "tool_key": key, "path": map.tool(&key)?.1 }))
        }
        Command::Call {
            tool,
            database_key,
            args,
        } => {
            let response = FileMap::open(map_path)?.dispatch(ToolRequest {
                request_id: None,
                tool,
                database_key,
                args,
            })?;
            print_json(&response)
        }
        Command::Serve => {
            iws_si_system_core::serve_json_lines(&map_path, io::stdin().lock(), io::stdout().lock())
        }
    }
}

fn main() {
    if let Err(error) = run().context("IWS SI system request failed") {
        eprintln!("{error:#}");
        std::process::exit(1);
    }
}
