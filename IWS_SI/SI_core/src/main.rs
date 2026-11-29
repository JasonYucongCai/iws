use std::path::PathBuf;

use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use iws_si::{
    migrate,
    runtime::{self, Runtime},
    verify,
};
use serde::Serialize;

#[derive(Parser)]
#[command(
    name = "iws-si",
    version,
    about = "Standalone Scientific Infrastructure SQLite data system"
)]
struct Arguments {
    #[arg(long, global = true, env = "IWS_SI_RUNTIME")]
    runtime: Option<PathBuf>,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    Init,
    Migrate {
        #[arg(long)]
        source_root: PathBuf,
        #[arg(long)]
        corpus: Option<String>,
    },
    Books,
    CreateCorpus {
        #[arg(long)]
        key: String,
        #[arg(long)]
        title: String,
    },
    List {
        #[arg(long)]
        corpus: String,
        #[arg(long, default_value_t = 20)]
        limit: u32,
        #[arg(long, default_value_t = 0)]
        offset: u32,
    },
    Search {
        query: String,
        #[arg(long)]
        corpus: Option<String>,
        #[arg(long, default_value_t = 20)]
        limit: u32,
    },
    Get {
        #[arg(long)]
        id: String,
        #[arg(long)]
        section: Option<String>,
    },
    Add {
        #[arg(long)]
        corpus: String,
        #[arg(long)]
        file: PathBuf,
    },
    Set {
        #[arg(long)]
        id: String,
        #[arg(long)]
        section: String,
        #[arg(long)]
        from: PathBuf,
    },
    AppendRun {
        #[arg(long)]
        id: String,
        #[arg(long)]
        run_id: String,
        #[arg(long)]
        from: PathBuf,
    },
    History {
        #[arg(long)]
        id: String,
    },
    Links {
        #[arg(long)]
        id: String,
    },
    Export {
        #[arg(long)]
        id: String,
        #[arg(long)]
        output: PathBuf,
        #[arg(long)]
        original: bool,
    },
    Verify {
        #[arg(long)]
        source_root: Option<PathBuf>,
        #[arg(long)]
        report: Option<PathBuf>,
    },
}

fn print_json(value: &impl Serialize) -> Result<()> {
    serde_json::to_writer_pretty(std::io::stdout().lock(), value)?;
    println!();
    Ok(())
}

fn main() -> Result<()> {
    let arguments = Arguments::parse();
    let root = arguments.runtime.unwrap_or_else(runtime::default_runtime);
    match arguments.command {
        Command::Init => {
            Runtime::initialize(&root)?;
            print_json(&serde_json::json!({"runtime": root, "status": "initialized"}))
        }
        Command::Migrate {
            source_root,
            corpus,
        } => print_json(&migrate::migrate(&source_root, &root, corpus.as_deref())?),
        command => {
            let runtime = Runtime::open(&root)?;
            match command {
                Command::Books => print_json(&runtime.books()?),
                Command::CreateCorpus { key, title } => {
                    runtime.create_corpus(&key, &title)?;
                    print_json(&serde_json::json!({"corpus": key, "status": "created"}))
                }
                Command::List {
                    corpus,
                    limit,
                    offset,
                } => print_json(&runtime.list(&corpus, limit, offset)?),
                Command::Search {
                    query,
                    corpus,
                    limit,
                } => print_json(&runtime.search(&query, corpus.as_deref(), limit)?),
                Command::Get { id, section } => {
                    let record = runtime.get(&id)?;
                    if let Some(section) = section {
                        println!("{}", runtime::section_value(&record, &section)?);
                        Ok(())
                    } else {
                        print_json(&record)
                    }
                }
                Command::Add { corpus, file } => {
                    print_json(&serde_json::json!({"si_id": runtime.add(&corpus, &file)?}))
                }
                Command::Set { id, section, from } => {
                    runtime.set_section(
                        &id,
                        &section,
                        &std::fs::read_to_string(&from)
                            .with_context(|| format!("Read {}", from.display()))?,
                    )?;
                    print_json(
                        &serde_json::json!({"si_id": id, "section": section, "status": "updated"}),
                    )
                }
                Command::AppendRun { id, run_id, from } => {
                    runtime.append_run(&id, &run_id, &std::fs::read_to_string(&from)?)?;
                    print_json(
                        &serde_json::json!({"si_id": id, "run_id": run_id, "status": "appended"}),
                    )
                }
                Command::History { id } => print_json(&runtime.history(&id)?),
                Command::Links { id } => print_json(&runtime.links(&id)?),
                Command::Export {
                    id,
                    output,
                    original,
                } => print_json(
                    &serde_json::json!({"file": runtime.export(&id, &output, original)?}),
                ),
                Command::Verify {
                    source_root,
                    report,
                } => {
                    let result = verify::verify(&runtime, source_root.as_deref())?;
                    if let Some(path) = report {
                        let parent = path
                            .parent()
                            .filter(|parent| !parent.as_os_str().is_empty())
                            .unwrap_or(std::path::Path::new("."));
                        std::fs::create_dir_all(parent)?;
                        let mut file = tempfile::NamedTempFile::new_in(parent)?;
                        serde_json::to_writer_pretty(file.as_file_mut(), &result)?;
                        file.persist(&path).map_err(|error| error.error)?;
                    }
                    print_json(&result)
                }
                Command::Init | Command::Migrate { .. } => unreachable!(),
            }
        }
    }
}
