use std::path::PathBuf;

use clap::{Parser, Subcommand};
use iws_system::composition::{inspect, prepare, SystemError}; // iws-system route CLI validation through read-only inspection 2026-12-03-18-00
use iws_system_utility::secrets::OsSecretStore;
use iws_utility::secret::SecretReference;
use tokio::signal;
use zeroize::Zeroizing;

#[path = "../../../IWS_Aresenal/OCR_module_arsenal/OCR_module_representations/ocr_terminal.rs"]
mod ocr_terminal;

#[derive(Debug, Parser)]
#[command(
    name = "iws",
    version,
    about = "Information Welfare System local runtime"
)]
struct Cli {
    #[arg(
        long,
        global = true,
        default_value = "IWS_System/runtime/profiles/deployment.offline.toml"
    )]
    config: PathBuf,
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    Init {
        #[arg(long, default_value = "IWS_System/runtime/profiles")]
        directory: PathBuf,
        #[arg(long, default_value = ".")]
        workspace: PathBuf,
    },
    Chat {
        #[arg(long, default_value = "copilot")]
        agent: String,
        message: String,
    },
    Ocr {
        filename: String,
        #[arg(long)]
        json: bool,
        #[arg(long, default_value = ".")]
        workspace: PathBuf,
    },
    Doctor,
    Validate,
    Serve,
    Secrets {
        #[command(subcommand)]
        action: SecretCommand,
    },
}

#[derive(Debug, Subcommand)]
enum SecretCommand {
    Set { reference: String },
    Status { reference: String },
    Delete { reference: String },
}

#[tokio::main]
async fn main() {
    if let Err(error) = run(Cli::parse()).await {
        eprintln!("iws: {error}");
        std::process::exit(1);
    }
}

async fn run(cli: Cli) -> Result<(), SystemError> {
    match cli.command {
        Command::Init {
            directory,
            workspace,
        } => {
            iws_system::facilitation::initialize_profiles(&directory, &workspace)?;
            println!(
                "Created four Rust agent manifests, their IPP declaration, and the Offline deployment profile."
            );
            Ok(())
        }
        Command::Chat { agent, message } => {
            let prepared = prepare(&cli.config).await?;
            let result = prepared
                .node
                .invoke(
                    &agent,
                    uuid::Uuid::new_v4().to_string(),
                    None,
                    serde_json::json!({"message": message, "history": []}),
                )
                .await
                .map_err(|error| SystemError::AgentBinding(error.to_string()))?;
            println!("{}", result.output["message"].as_str().unwrap_or_default());
            prepared
                .node
                .drain()
                .await
                .map_err(|error| SystemError::AgentBinding(error.to_string()))?;
            Ok(())
        }
        Command::Ocr {
            filename,
            json,
            workspace,
        } => ocr_terminal::run(&workspace, &filename, json).await,
        Command::Doctor | Command::Validate => {
            let inspection = inspect(&cli.config)?; // iws-system inspect configuration without activating runtime services 2026-12-03-18-00
            println!( // iws-system report static validation without claiming runtime readiness 2026-12-03-18-00
                "Profile {:?} is structurally valid (IPP node {:?}, {} channels); runtime and storage were not activated.", // iws-system state the inspection boundary explicitly 2026-12-03-18-00
                inspection.profile_id, // iws-system identify the inspected profile 2026-12-03-18-00
                inspection.node_id, // iws-system identify the validated IPP node 2026-12-03-18-00
                inspection.channel_ids.len() // iws-system report the validated channel count 2026-12-03-18-00
            ); // iws-system finish the inspection status message 2026-12-03-18-00
            Ok(())
        }
        Command::Serve => {
            let prepared = iws_system::composition::prepare_browser(&cli.config).await?;
            println!("IWS local interface: {}", prepared.launch_url);
            println!("Press Ctrl+C to stop.");
            let iws_system::composition::RunningSystem {
                listener,
                router,
                node,
                automation_scheduler,
                ..
            } = prepared;
            let server_result = axum::serve(listener, router)
                .with_graceful_shutdown(async {
                    let _ = signal::ctrl_c().await;
                })
                .await;
            if let Some(scheduler) = automation_scheduler {
                scheduler.abort();
                let _ = scheduler.await;
            }
            server_result.map_err(SystemError::Listener)?;
            node.drain()
                .await
                .map_err(|error| SystemError::AgentBinding(error.to_string()))
        }
        Command::Secrets { action } => {
            let store = OsSecretStore;
            match action {
                SecretCommand::Set { reference } => {
                    let reference = SecretReference::parse(reference)
                        .map_err(SystemError::InvalidSecretReference)?;
                    let value = Zeroizing::new(
                        rpassword::prompt_password("Credential value: ")
                            .map_err(SystemError::SecretPrompt)?
                            .into_bytes(),
                    );
                    if value.is_empty() {
                        return Err(SystemError::EmptySecret);
                    }
                    let confirmation = Zeroizing::new(
                        rpassword::prompt_password("Confirm credential value: ")
                            .map_err(SystemError::SecretPrompt)?
                            .into_bytes(),
                    );
                    if value.as_slice() != confirmation.as_slice() {
                        return Err(SystemError::SecretMismatch);
                    }
                    store
                        .store(reference, value)
                        .await
                        .map_err(SystemError::SecretStore)?;
                    println!("Credential stored in the operating-system credential store.");
                }
                SecretCommand::Status { reference } => {
                    let reference = SecretReference::parse(reference)
                        .map_err(SystemError::InvalidSecretReference)?;
                    let configured = store
                        .contains(reference)
                        .await
                        .map_err(SystemError::SecretStore)?;
                    println!("Credential configured: {configured}");
                }
                SecretCommand::Delete { reference } => {
                    let reference = SecretReference::parse(reference)
                        .map_err(SystemError::InvalidSecretReference)?;
                    store
                        .delete(reference)
                        .await
                        .map_err(SystemError::SecretStore)?;
                    println!("Credential deleted from the operating-system credential store.");
                }
            }
            Ok(())
        }
    }
}
