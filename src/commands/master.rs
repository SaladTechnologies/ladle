use crate::config::Config;
use crate::crypto;
use crate::erc20::{get_token_balance, get_token_info};
use crate::storage::{MasterWallet, Storage};
use crate::wallet;
use alloy::primitives::Address;
use alloy::providers::{Provider, ProviderBuilder};
use anyhow::{Context, Result};
use dialoguer::{Input, Password};

pub async fn create_master(config: &Config) -> Result<()> {
    println!("Creating new master wallet...\n");

    // Get wallet name
    let name: String = Input::new()
        .with_prompt("Wallet name")
        .interact_text()?;

    // Get private key
    let private_key: String = Password::new()
        .with_prompt("Private key (will be hidden)")
        .interact()?;

    // Validate private key
    wallet::validate_private_key(&private_key)
        .context("Invalid private key")?;

    // Get password for encryption
    let password: String = Password::new()
        .with_prompt("Password for encrypting this wallet")
        .with_confirmation("Confirm password", "Passwords don't match")
        .interact()?;

    // Derive address from private key
    let address = wallet::get_address_from_private_key(&private_key)?;

    // Encrypt the private key
    let encrypted_private_key = crypto::encrypt_private_key(&private_key, &password)?;

    // Load storage and add master wallet
    let mut storage = Storage::load(&config.data_dir)?;
    let master = MasterWallet {
        name: name.clone(),
        address: address.clone(),
        encrypted_private_key,
    };

    storage.add_master(master)?;
    storage.save(&config.data_dir)?;

    println!("\n✓ Master wallet '{}' created successfully!", name);
    println!("  Address: {}", address);

    Ok(())
}

pub async fn list_masters(config: &Config) -> Result<()> {
    let storage = Storage::load(&config.data_dir)?;
    let masters = storage.list_masters();

    if masters.is_empty() {
        println!("No master wallets found.");
        println!("\nRun 'ladle master create' to create your first master wallet.");
        return Ok(());
    }

    println!("Master Wallets:\n");
    for master in &masters {
        println!("  {} ({})", master.name, master.address);
    }
    println!("\nTotal: {} master wallet(s)", masters.len());

    Ok(())
}

pub async fn status_master(config: &Config, name: &str) -> Result<()> {
    let storage = Storage::load(&config.data_dir)?;
    let master = storage
        .get_master(name)
        .context(format!("Master wallet '{}' not found", name))?;

    println!("Master Wallet: {}\n", master.name);
    println!("Address: {}\n", master.address);

    // Connect to provider
    let provider = ProviderBuilder::new()
        .on_http(config.rpc_url.parse().context("Invalid RPC URL")?);

    // Get native currency symbol
    let native_symbol = crate::chain::get_native_currency_symbol(&provider)
        .await
        .unwrap_or_else(|_| "ETH".to_string());

    // Get native token balance
    let address: Address = master.address.parse()?;
    let native_balance = provider
        .get_balance(address)
        .await
        .context("Failed to fetch native balance")?;

    println!("Balances:");
    println!("  {}: {}", native_symbol, format_eth(native_balance));

    // Get ERC-20 balances
    if !config.token_addresses.is_empty() {
        for token_addr in &config.token_addresses {
            match get_token_info(token_addr, &provider).await {
                Ok(info) => {
                    match get_token_balance(token_addr, &master.address, &provider).await {
                        Ok(balance) => {
                            let formatted =
                                crate::erc20::format_token_amount(balance, info.decimals);
                            println!("  {}: {}", info.symbol, formatted);
                        }
                        Err(e) => {
                            println!("  {}: Error fetching balance - {}", token_addr, e);
                        }
                    }
                }
                Err(e) => {
                    println!("  {}: Error fetching token info - {}", token_addr, e);
                }
            }
        }
    }

    Ok(())
}

fn format_eth(wei: alloy::primitives::U256) -> String {
    crate::erc20::format_token_amount(wei, 18)
}
