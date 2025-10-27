mod chain;
mod commands;
mod config;
mod crypto;
mod disperser;
mod erc20;
mod storage;
mod wallet;

use anyhow::Result;
use clap::{Parser, Subcommand};

const VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Parser)]
#[command(
    name = "ladle",
    about = "EVM wallet manager for bulk account funding",
    version = VERSION,
    disable_help_subcommand = true
)]
struct Cli {
    #[command(subcommand)]
    command: Option<Commands>,
}

#[derive(Subcommand)]
enum Commands {
    /// Show version information
    Version,

    /// Show help message
    Help,

    /// Master wallet commands
    #[command(subcommand)]
    Master(MasterCommands),

    /// Slave wallet commands
    #[command(subcommand)]
    Slave(SlaveCommands),
}

#[derive(Subcommand)]
enum MasterCommands {
    /// Create a new master wallet
    Create,

    /// List all master wallets
    List,

    /// Show status and balances of a master wallet
    Status {
        /// Name of the master wallet
        name: String,
    },
}

#[derive(Subcommand)]
enum SlaveCommands {
    /// Create a new group of slave wallets
    Create,

    /// List all slave wallet groups
    List,

    /// Fund a slave wallet group from a master wallet
    Fund,

    /// Sweep funds from a slave group back to a master wallet
    Sweep,

    /// Export a slave group with private keys to CSV
    Export,
}

fn print_help() {
    println!("ladle v{}", VERSION);
    println!("EVM wallet manager for bulk account funding\n");
    println!("USAGE:");
    println!("    ladle [COMMAND]\n");
    println!("COMMANDS:");
    println!("    master    Master wallet commands");
    println!("      create    Create a new master wallet");
    println!("      list      List all master wallets");
    println!("      status    Show status and balances of a master wallet");
    println!();
    println!("    slave     Slave wallet commands");
    println!("      create    Create a new group of slave wallets");
    println!("      list      List all slave wallet groups");
    println!("      fund      Fund a slave wallet group from a master wallet");
    println!("      sweep     Sweep funds from a slave group back to a master wallet");
    println!("      export    Export a slave group with private keys to CSV");
    println!();
    println!("    version   Show version information");
    println!("    help      Show this help message\n");
    println!("For more information about a specific command, run:");
    println!("    ladle <command> --help");
}

#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();

    // If no command provided, show help
    let command = match cli.command {
        Some(cmd) => cmd,
        None => {
            print_help();
            return Ok(());
        }
    };

    match command {
        Commands::Version => {
            println!("ladle v{}", VERSION);
            Ok(())
        }

        Commands::Help => {
            print_help();
            Ok(())
        }

        Commands::Master(master_cmd) => {
            let config = config::Config::load()?;

            match master_cmd {
                MasterCommands::Create => commands::master::create_master(&config).await,
                MasterCommands::List => commands::master::list_masters(&config).await,
                MasterCommands::Status { name } => {
                    commands::master::status_master(&config, &name).await
                }
            }
        }

        Commands::Slave(slave_cmd) => {
            let config = config::Config::load()?;

            match slave_cmd {
                SlaveCommands::Create => commands::slave::create_slaves(&config).await,
                SlaveCommands::List => commands::slave::list_slaves(&config).await,
                SlaveCommands::Fund => commands::slave::fund_slaves(&config).await,
                SlaveCommands::Sweep => commands::slave::sweep_slaves(&config).await,
                SlaveCommands::Export => commands::slave::export_slaves(&config).await,
            }
        }
    }
}
