use crate::config::Config;
use crate::crypto;
use crate::disperser::IDisperse;
use crate::erc20::{get_token_info, IERC20};
use crate::storage::{MasterWallet, SlaveGroup, SlaveWallet, Storage};
use crate::wallet;
use alloy::network::{Ethereum, EthereumWallet, TransactionBuilder};
use alloy::primitives::{Address, U256};
use alloy::providers::{Provider, ProviderBuilder};
use alloy::rpc::types::TransactionRequest;
use alloy::signers::local::PrivateKeySigner;
use alloy::transports::http::{Client, Http};
use anyhow::{Context, Result};
use csv::Writer;
use dialoguer::{Confirm, Input, Password};
use indicatif::{ProgressBar, ProgressStyle};

pub async fn create_slaves(config: &Config) -> Result<()> {
    println!("Creating new slave wallet group...\n");

    // Get group name
    let group_name: String = Input::new()
        .with_prompt("Group name")
        .interact_text()?;

    // Get wallet count
    let count: usize = Input::new()
        .with_prompt("Number of wallets")
        .interact_text()?;

    if count == 0 {
        anyhow::bail!("Count must be greater than 0");
    }

    // Get password for encryption
    let password: String = Password::new()
        .with_prompt("Password for encrypting this group")
        .with_confirmation("Confirm password", "Passwords don't match")
        .interact()?;

    println!("\nGenerating {} wallets...", count);

    let mut wallets = Vec::new();
    let mut csv_records = Vec::new();

    for i in 0..count {
        if i > 0 && i % 100 == 0 {
            println!("  Generated {}/{} wallets...", i, count);
        }

        let (address, private_key) = wallet::generate_wallet()?;
        let encrypted_private_key = crypto::encrypt_private_key(&private_key, &password)?;

        wallets.push(SlaveWallet {
            address: address.clone(),
            encrypted_private_key,
        });

        csv_records.push(address);
    }

    println!("  Generated {}/{} wallets.", count, count);

    // Save to storage
    let mut storage = Storage::load(&config.data_dir)?;
    let group = SlaveGroup {
        name: group_name.clone(),
        wallets,
    };

    storage.add_slave_group(group)?;
    storage.save(&config.data_dir)?;

    // Write CSV
    let csv_path = format!("slaves_{}.csv", group_name);
    let mut wtr = Writer::from_path(&csv_path)
        .context("Failed to create CSV file")?;

    wtr.write_record(&["Address"])?;
    for address in csv_records {
        wtr.write_record(&[address])?;
    }
    wtr.flush()?;

    println!("\n✓ Slave group '{}' created with {} wallets!", group_name, count);
    println!("  Wallet addresses exported to: {}", csv_path);

    Ok(())
}

pub async fn list_slaves(config: &Config) -> Result<()> {
    let storage = Storage::load(&config.data_dir)?;
    let groups = storage.list_slave_groups();

    if groups.is_empty() {
        println!("No slave wallet groups found.");
        println!("\nRun 'ladle slave create' to create your first slave group.");
        return Ok(());
    }

    println!("Slave Wallet Groups:\n");
    for group in &groups {
        println!("  {} ({} wallets)", group.name, group.wallets.len());
    }
    println!("\nTotal: {} group(s)", groups.len());

    Ok(())
}

pub async fn fund_slaves(config: &Config) -> Result<()> {
    println!("Fund slave wallet group...\n");

    // Load storage
    let storage = Storage::load(&config.data_dir)?;

    // Select master wallet
    let masters = storage.list_masters();
    if masters.is_empty() {
        anyhow::bail!("No master wallets found. Create one with 'ladle master create'");
    }

    println!("Available master wallets:");
    for master in &masters {
        println!("  - {}", master.name);
    }

    let master_name: String = Input::new()
        .with_prompt("Master wallet to fund from")
        .interact_text()?;

    let master = storage
        .get_master(&master_name)
        .context(format!("Master wallet '{}' not found", master_name))?
        .clone();

    // Select slave group
    let groups = storage.list_slave_groups();
    if groups.is_empty() {
        anyhow::bail!("No slave groups found. Create one with 'ladle slave create'");
    }

    println!("\nAvailable slave groups:");
    for group in &groups {
        println!("  - {} ({} wallets)", group.name, group.wallets.len());
    }

    let group_name: String = Input::new()
        .with_prompt("Slave group to fund")
        .interact_text()?;

    let group = storage
        .get_slave_group(&group_name)
        .context(format!("Slave group '{}' not found", group_name))?
        .clone();

    // Connect to provider
    let provider = ProviderBuilder::new()
        .on_http(config.rpc_url.parse().context("Invalid RPC URL")?);

    // Get native currency symbol
    let native_symbol = crate::chain::get_native_currency_symbol(&provider)
        .await
        .unwrap_or_else(|_| "ETH".to_string());

    // Get amounts
    let native_amount_str: String = Input::new()
        .with_prompt(format!("Native token amount per wallet ({})", native_symbol))
        .interact_text()?;

    let native_amount = parse_eth(&native_amount_str)?;

    // Get token amounts
    let mut token_amounts = Vec::new();
    if !config.token_addresses.is_empty() {
        for token_addr in &config.token_addresses {
            let info = get_token_info(token_addr, &provider).await?;
            let amount_str: String = Input::new()
                .with_prompt(format!("{} amount per wallet", info.symbol))
                .interact_text()?;

            let amount = parse_token_amount(&amount_str, info.decimals)?;
            token_amounts.push((token_addr.clone(), info, amount));
        }
    }

    // Get master password
    let master_password: String = Password::new()
        .with_prompt(format!("Password for master wallet '{}'", master.name))
        .interact()?;

    // Decrypt master private key
    let master_private_key =
        crypto::decrypt_private_key(&master.encrypted_private_key, &master_password)?;

    // Execute funding
    println!("\nFunding {} wallets...", group.wallets.len());

    let result = execute_funding(
        config,
        &master,
        &master_private_key,
        &group,
        native_amount,
        &token_amounts,
    )
    .await?;

    println!("\n✓ Funding complete!");
    println!("  Funded: {} wallets", group.wallets.len());
    println!("  Funding details exported to: {}", result);

    Ok(())
}

async fn execute_funding(
    config: &Config,
    _master: &MasterWallet,
    master_private_key: &str,
    group: &SlaveGroup,
    native_amount: U256,
    token_amounts: &[(String, crate::erc20::TokenInfo, U256)],
) -> Result<String> {
    // Create signer and wallet
    let signer: PrivateKeySigner = master_private_key.parse()
        .context("Failed to parse master private key")?;
    let wallet = EthereumWallet::from(signer);

    // Create provider with wallet
    let provider = ProviderBuilder::new()
        .with_recommended_fillers()
        .wallet(wallet)
        .on_http(config.rpc_url.parse().context("Invalid RPC URL")?);

    // Get native currency symbol
    let native_symbol = crate::chain::get_native_currency_symbol(&provider)
        .await
        .unwrap_or_else(|_| "ETH".to_string());

    let csv_path = format!("funding_{}_{}.csv", group.name, chrono::Utc::now().timestamp());
    let mut wtr = Writer::from_path(&csv_path)?;
    wtr.write_record(&["Address", "Amount", "Token", "Transaction"])?;

    // Get base gas price
    let base_gas_price = provider.get_gas_price().await?;
    let multiplier = 1.0 + (config.gas_price_multiplier / 100.0);
    let gas_price = ((base_gas_price as f64) * multiplier) as u128;

    // Check if we should use disperser
    let use_disperser = config.disperser_address.is_some();

    // Fund native token
    if !native_amount.is_zero() {
        if use_disperser {
            fund_native_batched(config, &provider, group, native_amount, gas_price, &native_symbol, &mut wtr).await?;
        } else {
            fund_native_individual(config, &provider, group, native_amount, gas_price, &native_symbol, &mut wtr).await?;
        }
    }

    // Fund ERC-20 tokens
    for (token_addr, info, amount) in token_amounts {
        if amount.is_zero() {
            continue;
        }

        if use_disperser {
            fund_token_batched(config, &provider, group, token_addr, info, *amount, gas_price, &mut wtr).await?;
        } else {
            fund_token_individual(config, &provider, group, token_addr, info, *amount, gas_price, &mut wtr).await?;
        }
    }

    wtr.flush()?;
    Ok(csv_path)
}

async fn fund_native_batched<P>(
    config: &Config,
    provider: &P,
    group: &SlaveGroup,
    amount_per_wallet: U256,
    gas_price: u128,
    native_symbol: &str,
    wtr: &mut Writer<std::fs::File>,
) -> Result<()>
where
    P: Provider<Http<Client>, Ethereum>,
{
    let disperser_addr: Address = config.disperser_address.as_ref().unwrap().parse()?;
    let disperser = IDisperse::new(disperser_addr, provider);

    println!("  Sending {} (batched)...", native_symbol);

    let batches: Vec<_> = group.wallets.chunks(config.maximum_batch_size).collect();
    let pb = ProgressBar::new(batches.len() as u64);
    pb.set_style(ProgressStyle::default_bar()
        .template("[{elapsed_precise}] {bar:40.cyan/blue} {pos}/{len} batches {msg}")
        .unwrap()
        .progress_chars("=>-"));

    for (batch_idx, batch) in batches.iter().enumerate() {
        let recipients: Vec<Address> = batch.iter()
            .map(|w| w.address.parse())
            .collect::<Result<Vec<_>, _>>()?;
        let amounts: Vec<U256> = vec![amount_per_wallet; batch.len()];
        let total_value: U256 = amounts.iter().sum();

        for attempt in 0..=config.max_retries {
            match disperser.disperseEther(recipients.clone(), amounts.clone())
                .value(total_value)
                .gas_price(gas_price)
                .send()
                .await
            {
                Ok(pending_tx) => {
                    let tx_hash = *pending_tx.tx_hash();

                    // Wait for confirmation with timeout
                    let timeout_duration = tokio::time::Duration::from_secs(config.transaction_timeout);
                    tokio::time::timeout(timeout_duration, pending_tx.get_receipt())
                        .await
                        .context(format!("Transaction timed out after {} seconds", config.transaction_timeout))??;

                    let tx_link = config.get_tx_link(&format!("{:?}", tx_hash));
                    let amount_str = format_eth(amount_per_wallet);

                    for wallet in batch.iter() {
                        wtr.write_record(&[&wallet.address, &amount_str, native_symbol, &tx_link])?;
                    }

                    pb.inc(1);
                    pb.set_message(format!("Funded {} wallets", (batch_idx + 1) * config.maximum_batch_size.min(group.wallets.len())));
                    break;
                }
                Err(e) => {
                    if attempt >= config.max_retries {
                        pb.finish_and_clear();
                        wtr.flush()?;

                        // Create error CSV showing unfunded wallets
                        create_error_csv(group, batch_idx, &batches, native_symbol)?;

                        anyhow::bail!(
                            "Failed to fund batch {}/{} with {} after {} attempts: {}. Error CSV created showing unfunded wallets.",
                            batch_idx + 1,
                            batches.len(),
                            native_symbol,
                            attempt + 1,
                            e
                        );
                    }
                    tokio::time::sleep(tokio::time::Duration::from_secs(2)).await;
                }
            }
        }
    }

    pb.finish_with_message(format!("Funded {} wallets", group.wallets.len()));
    Ok(())
}

async fn fund_native_individual<P>(
    config: &Config,
    provider: &P,
    group: &SlaveGroup,
    amount: U256,
    gas_price: u128,
    native_symbol: &str,
    wtr: &mut Writer<std::fs::File>,
) -> Result<()>
where
    P: Provider<Http<Client>, Ethereum>,
{
    println!("  Sending {}...", native_symbol);

    let pb = ProgressBar::new(group.wallets.len() as u64);
    pb.set_style(ProgressStyle::default_bar()
        .template("[{elapsed_precise}] {bar:40.cyan/blue} {pos}/{len} wallets {msg}")
        .unwrap()
        .progress_chars("=>-"));

    for (idx, slave) in group.wallets.iter().enumerate() {
        let to: Address = slave.address.parse()?;

        for attempt in 0..=config.max_retries {
            match send_native(provider, to, amount, gas_price, config.transaction_timeout).await {
                Ok(tx_hash) => {
                    let tx_link = config.get_tx_link(&format!("{:?}", tx_hash));
                    let amount_eth = format_eth(amount);
                    wtr.write_record(&[&slave.address, &amount_eth, native_symbol, &tx_link])?;

                    pb.inc(1);
                    break;
                }
                Err(e) => {
                    if attempt >= config.max_retries {
                        pb.finish_and_clear();
                        anyhow::bail!(
                            "Failed to fund wallet {} after {} attempts: {}. {} wallets funded, {} remaining.",
                            slave.address,
                            attempt + 1,
                            e,
                            idx,
                            group.wallets.len() - idx
                        );
                    }
                    tokio::time::sleep(tokio::time::Duration::from_secs(2)).await;
                }
            }
        }
    }

    pb.finish_with_message(format!("Funded {} wallets", group.wallets.len()));
    Ok(())
}

async fn fund_token_batched<P>(
    config: &Config,
    provider: &P,
    group: &SlaveGroup,
    token_addr: &str,
    info: &crate::erc20::TokenInfo,
    amount_per_wallet: U256,
    gas_price: u128,
    wtr: &mut Writer<std::fs::File>,
) -> Result<()>
where
    P: Provider<Http<Client>, Ethereum>,
{
    let disperser_addr: Address = config.disperser_address.as_ref().unwrap().parse()?;
    let disperser = IDisperse::new(disperser_addr, provider);
    let token_address: Address = token_addr.parse()?;
    let token_contract = IERC20::new(token_address, provider);

    println!("  Sending {} (batched)...", info.symbol);

    // Calculate total amount needed for all wallets
    let total_amount = amount_per_wallet * U256::from(group.wallets.len());

    // Approve disperser contract to spend tokens
    println!("    Approving disperser contract...");
    let approve_call = token_contract.approve(disperser_addr, total_amount).gas_price(gas_price);
    let approve_tx = approve_call.send().await
        .context(format!("Failed to send approval transaction for {}", info.symbol))?;

    // Wait for approval confirmation with timeout
    let timeout_duration = tokio::time::Duration::from_secs(config.transaction_timeout);
    tokio::time::timeout(timeout_duration, approve_tx.get_receipt())
        .await
        .context(format!("Approval transaction timed out after {} seconds", config.transaction_timeout))?
        .context(format!("Failed to confirm approval transaction for {}", info.symbol))?;
    println!("    Approval confirmed");

    let batches: Vec<_> = group.wallets.chunks(config.maximum_batch_size).collect();
    let pb = ProgressBar::new(batches.len() as u64);
    pb.set_style(ProgressStyle::default_bar()
        .template("[{elapsed_precise}] {bar:40.cyan/blue} {pos}/{len} batches {msg}")
        .unwrap()
        .progress_chars("=>-"));

    for (batch_idx, batch) in batches.iter().enumerate() {
        let recipients: Vec<Address> = batch.iter()
            .map(|w| w.address.parse())
            .collect::<Result<Vec<_>, _>>()?;
        let amounts: Vec<U256> = vec![amount_per_wallet; batch.len()];

        for attempt in 0..=config.max_retries {
            match disperser.disperseToken(token_address, recipients.clone(), amounts.clone())
                .gas_price(gas_price)
                .send()
                .await
            {
                Ok(pending_tx) => {
                    let tx_hash = *pending_tx.tx_hash();

                    // Wait for confirmation with timeout
                    let timeout_duration = tokio::time::Duration::from_secs(config.transaction_timeout);
                    tokio::time::timeout(timeout_duration, pending_tx.get_receipt())
                        .await
                        .context(format!("Transaction timed out after {} seconds", config.transaction_timeout))??;

                    let tx_link = config.get_tx_link(&format!("{:?}", tx_hash));
                    let amount_str = crate::erc20::format_token_amount(amount_per_wallet, info.decimals);

                    for wallet in batch.iter() {
                        wtr.write_record(&[&wallet.address, &amount_str, &info.symbol, &tx_link])?;
                    }

                    pb.inc(1);
                    pb.set_message(format!("Funded {} wallets", (batch_idx + 1) * config.maximum_batch_size.min(group.wallets.len())));
                    break;
                }
                Err(e) => {
                    if attempt >= config.max_retries {
                        pb.finish_and_clear();
                        wtr.flush()?;

                        // Create error CSV showing unfunded wallets
                        create_error_csv(group, batch_idx, &batches, info.symbol.as_str())?;

                        anyhow::bail!(
                            "Failed to fund batch {}/{} with {} after {} attempts: {}. Error CSV created showing unfunded wallets.",
                            batch_idx + 1,
                            batches.len(),
                            info.symbol,
                            attempt + 1,
                            e
                        );
                    }
                    tokio::time::sleep(tokio::time::Duration::from_secs(2)).await;
                }
            }
        }
    }

    pb.finish_with_message(format!("Funded {} wallets", group.wallets.len()));
    Ok(())
}

async fn fund_token_individual<P>(
    config: &Config,
    provider: &P,
    group: &SlaveGroup,
    token_addr: &str,
    info: &crate::erc20::TokenInfo,
    amount: U256,
    gas_price: u128,
    wtr: &mut Writer<std::fs::File>,
) -> Result<()>
where
    P: Provider<Http<Client>, Ethereum>,
{
    println!("  Sending {}...", info.symbol);

    let token_address: Address = token_addr.parse()?;
    let contract = IERC20::new(token_address, provider);

    let pb = ProgressBar::new(group.wallets.len() as u64);
    pb.set_style(ProgressStyle::default_bar()
        .template("[{elapsed_precise}] {bar:40.cyan/blue} {pos}/{len} wallets {msg}")
        .unwrap()
        .progress_chars("=>-"));

    for (idx, slave) in group.wallets.iter().enumerate() {
        let to: Address = slave.address.parse()?;

        for attempt in 0..=config.max_retries {
            match send_token(&contract, to, amount, gas_price, config.transaction_timeout).await {
                Ok(tx_hash) => {
                    let tx_link = config.get_tx_link(&format!("{:?}", tx_hash));
                    let amount_str = crate::erc20::format_token_amount(amount, info.decimals);
                    wtr.write_record(&[&slave.address, &amount_str, &info.symbol, &tx_link])?;

                    pb.inc(1);
                    break;
                }
                Err(e) => {
                    if attempt >= config.max_retries {
                        pb.finish_and_clear();
                        anyhow::bail!(
                            "Failed to fund wallet {} with {} after {} attempts: {}. {} wallets funded, {} remaining.",
                            slave.address,
                            info.symbol,
                            attempt + 1,
                            e,
                            idx,
                            group.wallets.len() - idx
                        );
                    }
                    tokio::time::sleep(tokio::time::Duration::from_secs(2)).await;
                }
            }
        }
    }

    pb.finish_with_message(format!("Funded {} wallets", group.wallets.len()));
    Ok(())
}
pub async fn sweep_slaves(config: &Config) -> Result<()> {
    println!("Sweep slave wallet group...\n");

    // Load storage
    let storage = Storage::load(&config.data_dir)?;

    // Select slave group
    let groups = storage.list_slave_groups();
    if groups.is_empty() {
        anyhow::bail!("No slave groups found. Create one with 'ladle slave create'");
    }

    println!("Available slave groups:");
    for group in &groups {
        println!("  - {} ({} wallets)", group.name, group.wallets.len());
    }

    let group_name: String = Input::new()
        .with_prompt("Slave group to sweep from")
        .interact_text()?;

    let group = storage
        .get_slave_group(&group_name)
        .context(format!("Slave group '{}' not found", group_name))?
        .clone();

    // Select master wallet
    let masters = storage.list_masters();
    if masters.is_empty() {
        anyhow::bail!("No master wallets found. Create one with 'ladle master create'");
    }

    println!("\nAvailable master wallets:");
    for master in &masters {
        println!("  - {}", master.name);
    }

    let master_name: String = Input::new()
        .with_prompt("Master wallet to sweep to")
        .interact_text()?;

    let master = storage
        .get_master(&master_name)
        .context(format!("Master wallet '{}' not found", master_name))?
        .clone();

    // Get slave group password
    let group_password: String = Password::new()
        .with_prompt(format!("Password for slave group '{}'", group.name))
        .interact()?;

    // Decrypt all slave private keys
    println!("\nDecrypting wallets...");
    let mut decrypted_slaves = Vec::new();
    for slave in &group.wallets {
        let private_key = crypto::decrypt_private_key(&slave.encrypted_private_key, &group_password)?;
        decrypted_slaves.push((slave.address.clone(), private_key));
    }

    // Execute sweep
    println!("Sweeping {} wallets...", decrypted_slaves.len());

    let csv_path = execute_sweep(config, &master, &group.name, decrypted_slaves).await?;

    println!("\n✓ Sweep complete!");
    println!("  Sweep details exported to: {}", csv_path);

    Ok(())
}

pub async fn export_slaves(config: &Config) -> Result<()> {
    println!("Export slave wallet group...\n");

    // Load storage
    let storage = Storage::load(&config.data_dir)?;

    // Select slave group
    let groups = storage.list_slave_groups();
    if groups.is_empty() {
        anyhow::bail!("No slave groups found. Create one with 'ladle slave create'");
    }

    println!("Available slave groups:");
    for group in &groups {
        println!("  - {} ({} wallets)", group.name, group.wallets.len());
    }

    let group_name: String = Input::new()
        .with_prompt("Slave group to export")
        .interact_text()?;

    let group = storage
        .get_slave_group(&group_name)
        .context(format!("Slave group '{}' not found", group_name))?
        .clone();

    // Warning about exporting private keys
    println!("\n⚠️  WARNING ⚠️");
    println!("This will export {} private keys in PLAIN TEXT to a CSV file.", group.wallets.len());
    println!("Anyone with access to this file will have FULL CONTROL of these wallets.");
    println!("Make sure to:");
    println!("  - Store the file securely");
    println!("  - Delete it when no longer needed");
    println!("  - Never share it or commit it to version control\n");

    let confirmed = Confirm::new()
        .with_prompt("Do you understand the risks and want to proceed?")
        .default(false)
        .interact()?;

    if !confirmed {
        println!("Export cancelled.");
        return Ok(());
    }

    // Get slave group password
    let group_password: String = Password::new()
        .with_prompt(format!("Password for slave group '{}'", group.name))
        .interact()?;

    // Decrypt all slave private keys
    println!("\nDecrypting wallets...");
    let mut decrypted_slaves = Vec::new();
    for slave in &group.wallets {
        let private_key = crypto::decrypt_private_key(&slave.encrypted_private_key, &group_password)?;
        decrypted_slaves.push((slave.address.clone(), private_key));
    }

    // Write CSV
    let csv_path = format!("export_{}_{}.csv", group.name, chrono::Utc::now().timestamp());
    let mut wtr = Writer::from_path(&csv_path)
        .context("Failed to create CSV file")?;

    wtr.write_record(&["Address", "PrivateKey"])?;
    for (address, private_key) in decrypted_slaves {
        wtr.write_record(&[address, private_key])?;
    }
    wtr.flush()?;

    println!("\n✓ Export complete!");
    println!("  Exported: {} wallets", group.wallets.len());
    println!("  File: {}", csv_path);
    println!("\n⚠️  Remember to handle this file securely and delete it when done!");

    Ok(())
}

async fn execute_sweep(
    config: &Config,
    master: &MasterWallet,
    group_name: &str,
    slaves: Vec<(String, String)>,
) -> Result<String> {
    let provider = ProviderBuilder::new()
        .on_http(config.rpc_url.parse().context("Invalid RPC URL")?);

    let master_address: Address = master.address.parse()?;

    // Get native currency symbol
    let native_symbol = crate::chain::get_native_currency_symbol(&provider)
        .await
        .unwrap_or_else(|_| "ETH".to_string());

    // Create CSV file
    let csv_path = format!("sweep_{}_{}.csv", group_name, chrono::Utc::now().timestamp());
    let mut wtr = Writer::from_path(&csv_path)?;
    wtr.write_record(&["Address", "Amount", "Token", "Transaction"])?;

    // Get token info
    let mut token_infos = Vec::new();
    for token_addr in &config.token_addresses {
        match get_token_info(token_addr, &provider).await {
            Ok(info) => token_infos.push((token_addr.clone(), info)),
            Err(e) => println!("  Warning: Failed to get info for {}: {}", token_addr, e),
        }
    }

    // Calculate gas price with multiplier
    let base_gas_price = provider.get_gas_price().await?;
    let multiplier = 1.0 + (config.gas_price_multiplier / 100.0);
    let gas_price = ((base_gas_price as f64) * multiplier) as u128;

    // Calculate rate limit delay (milliseconds between requests)
    let rate_limit_delay_ms = if config.rpc_rate_limit > 0 {
        1000 / config.rpc_rate_limit
    } else {
        0
    };

    // Sweep ERC-20 tokens first
    if !token_infos.is_empty() {
        println!("  Sweeping ERC-20 tokens...");
        for (token_addr, info) in &token_infos {
            println!("    Sweeping {} (parallel batches of {})...", info.symbol, config.sweep_batch_size);

            let pb = ProgressBar::new(slaves.len() as u64);
            pb.set_style(ProgressStyle::default_bar()
                .template("[{elapsed_precise}] {bar:40.cyan/blue} {pos}/{len} wallets {msg}")
                .unwrap()
                .progress_chars("=>-"));

            // Process in parallel batches
            for batch in slaves.chunks(config.sweep_batch_size) {
                let mut tasks = Vec::new();

                for (slave_addr, slave_key) in batch {
                    let token_addr = token_addr.clone();
                    let slave_addr = slave_addr.clone();
                    let slave_key = slave_key.clone();
                    let rpc_url = config.rpc_url.clone();
                    let max_retries = config.max_retries;
                    let decimals = info.decimals;
                    let timeout_secs = config.transaction_timeout;

                    let task = tokio::spawn(async move {
                        sweep_token_from_wallet(
                            &rpc_url,
                            &token_addr,
                            &slave_addr,
                            &slave_key,
                            master_address,
                            gas_price,
                            max_retries,
                            decimals,
                            timeout_secs,
                            rate_limit_delay_ms,
                        )
                        .await
                    });

                    tasks.push(task);
                }

                // Wait for all tasks in this batch to complete
                for task in tasks {
                    match task.await {
                        Ok(Ok(Some((address, amount, tx_hash)))) => {
                            let tx_link = config.get_tx_link(&format!("{:?}", tx_hash));
                            wtr.write_record(&[&address, &amount, &info.symbol, &tx_link])?;
                        }
                        Ok(Ok(None)) => {
                            // No balance, skipped
                        }
                        Ok(Err(e)) => {
                            println!("      Warning: {}", e);
                        }
                        Err(e) => {
                            println!("      Warning: Task failed: {}", e);
                        }
                    }
                    pb.inc(1);
                }
            }

            pb.finish_and_clear();
        }
    }

    // Sweep native token
    println!("  Sweeping {} (parallel batches of {})...", native_symbol, config.sweep_batch_size);

    let pb = ProgressBar::new(slaves.len() as u64);
    pb.set_style(ProgressStyle::default_bar()
        .template("[{elapsed_precise}] {bar:40.cyan/blue} {pos}/{len} wallets {msg}")
        .unwrap()
        .progress_chars("=>-"));

    // Process in parallel batches
    for batch in slaves.chunks(config.sweep_batch_size) {
        let mut tasks = Vec::new();

        for (slave_addr, slave_key) in batch {
            let slave_addr = slave_addr.clone();
            let slave_key = slave_key.clone();
            let rpc_url = config.rpc_url.clone();
            let max_retries = config.max_retries;
            let timeout_secs = config.transaction_timeout;

            let task = tokio::spawn(async move {
                sweep_native_from_wallet(
                    &rpc_url,
                    &slave_addr,
                    &slave_key,
                    master_address,
                    gas_price,
                    max_retries,
                    timeout_secs,
                    rate_limit_delay_ms,
                )
                .await
            });

            tasks.push(task);
        }

        // Wait for all tasks in this batch to complete
        for task in tasks {
            match task.await {
                Ok(Ok(Some((address, amount, tx_hash)))) => {
                    let tx_link = config.get_tx_link(&format!("{:?}", tx_hash));
                    let amount_str = format_eth(amount);
                    wtr.write_record(&[&address, &amount_str, &native_symbol, &tx_link])?;
                }
                Ok(Ok(None)) => {
                    // No balance, skipped
                }
                Ok(Err(e)) => {
                    println!("      Warning: {}", e);
                }
                Err(e) => {
                    println!("      Warning: Task failed: {}", e);
                }
            }
            pb.inc(1);
        }
    }

    pb.finish_and_clear();

    wtr.flush()?;
    Ok(csv_path)
}

async fn sweep_token_from_wallet(
    rpc_url: &str,
    token_addr: &str,
    slave_addr: &str,
    slave_key: &str,
    master_address: Address,
    gas_price: u128,
    max_retries: u32,
    decimals: u8,
    timeout_secs: u64,
    rate_limit_delay_ms: u64,
) -> Result<Option<(String, String, alloy::primitives::TxHash)>> {
    // Rate limiting: delay before RPC call
    if rate_limit_delay_ms > 0 {
        tokio::time::sleep(tokio::time::Duration::from_millis(rate_limit_delay_ms)).await;
    }

    // Create provider to check balance
    let provider = ProviderBuilder::new()
        .on_http(rpc_url.parse().context("Invalid RPC URL")?);

    // Check balance
    let balance = crate::erc20::get_token_balance(token_addr, slave_addr, &provider)
        .await?;

    if balance.is_zero() {
        return Ok(None);
    }

    // Create signer and provider for this slave
    let signer: PrivateKeySigner = slave_key.parse()?;
    let wallet = EthereumWallet::from(signer);
    let slave_provider = ProviderBuilder::new()
        .with_recommended_fillers()
        .wallet(wallet)
        .on_http(rpc_url.parse().context("Invalid RPC URL")?);

    let token_address: Address = token_addr.parse()?;
    let contract = IERC20::new(token_address, &slave_provider);

    // Send tokens to master with retries
    for attempt in 0..=max_retries {
        match send_token(&contract, master_address, balance, gas_price, timeout_secs).await {
            Ok(tx_hash) => {
                let amount_str = crate::erc20::format_token_amount(balance, decimals);
                return Ok(Some((slave_addr.to_string(), amount_str, tx_hash)));
            }
            Err(e) => {
                if attempt >= max_retries {
                    anyhow::bail!("Failed to sweep from {}: {}", slave_addr, e);
                }
                tokio::time::sleep(tokio::time::Duration::from_secs(2)).await;
            }
        }
    }

    Ok(None)
}

async fn sweep_native_from_wallet(
    rpc_url: &str,
    slave_addr: &str,
    slave_key: &str,
    master_address: Address,
    gas_price: u128,
    max_retries: u32,
    timeout_secs: u64,
    rate_limit_delay_ms: u64,
) -> Result<Option<(String, U256, alloy::primitives::TxHash)>> {
    // Rate limiting: delay before RPC call
    if rate_limit_delay_ms > 0 {
        tokio::time::sleep(tokio::time::Duration::from_millis(rate_limit_delay_ms)).await;
    }

    // Create provider to check balance
    let provider = ProviderBuilder::new()
        .on_http(rpc_url.parse().context("Invalid RPC URL")?);

    let slave_address: Address = slave_addr.parse()?;

    // Get balance
    let balance = provider.get_balance(slave_address).await?;

    if balance.is_zero() {
        return Ok(None);
    }

    // Estimate gas cost
    let gas_limit = 21000u128;
    let gas_cost = U256::from(gas_limit * gas_price);

    // Calculate amount to send (balance - gas cost)
    if balance <= gas_cost {
        // Not enough to cover gas
        return Ok(None);
    }

    let amount_to_send = balance - gas_cost;

    // Create signer and provider for this slave
    let signer: PrivateKeySigner = slave_key.parse()?;
    let wallet = EthereumWallet::from(signer);
    let slave_provider = ProviderBuilder::new()
        .with_recommended_fillers()
        .wallet(wallet)
        .on_http(rpc_url.parse().context("Invalid RPC URL")?);

    // Send transaction with retries
    for attempt in 0..=max_retries {
        match send_native(&slave_provider, master_address, amount_to_send, gas_price, timeout_secs).await {
            Ok(tx_hash) => {
                return Ok(Some((slave_addr.to_string(), amount_to_send, tx_hash)));
            }
            Err(e) => {
                if attempt >= max_retries {
                    anyhow::bail!("Failed to sweep from {}: {}", slave_addr, e);
                }
                tokio::time::sleep(tokio::time::Duration::from_secs(2)).await;
            }
        }
    }

    Ok(None)
}

async fn send_native<P>(
    provider: &P,
    to: Address,
    amount: U256,
    gas_price: u128,
    timeout_secs: u64,
) -> Result<alloy::primitives::TxHash>
where
    P: Provider<Http<Client>, Ethereum>,
{
    let tx = TransactionRequest::default()
        .with_to(to)
        .with_value(amount)
        .with_gas_price(gas_price);

    let pending_tx = provider.send_transaction(tx).await?;
    let tx_hash = *pending_tx.tx_hash();

    // Wait for confirmation with timeout
    let timeout_duration = tokio::time::Duration::from_secs(timeout_secs);
    tokio::time::timeout(timeout_duration, pending_tx.get_receipt())
        .await
        .context(format!("Transaction timed out after {} seconds", timeout_secs))??;

    Ok(tx_hash)
}

async fn send_token<P>(
    contract: &IERC20::IERC20Instance<Http<Client>, P, Ethereum>,
    to: Address,
    amount: U256,
    gas_price: u128,
    timeout_secs: u64,
) -> Result<alloy::primitives::TxHash>
where
    P: Provider<Http<Client>, Ethereum>,
{
    let call = contract.transfer(to, amount).gas_price(gas_price);
    let pending_tx = call.send().await?;
    let tx_hash = *pending_tx.tx_hash();

    // Wait for confirmation with timeout
    let timeout_duration = tokio::time::Duration::from_secs(timeout_secs);
    tokio::time::timeout(timeout_duration, pending_tx.get_receipt())
        .await
        .context(format!("Transaction timed out after {} seconds", timeout_secs))??;

    Ok(tx_hash)
}

fn parse_eth(s: &str) -> Result<U256> {
    parse_token_amount(s, 18)
}

fn parse_token_amount(s: &str, decimals: u8) -> Result<U256> {
    let parts: Vec<&str> = s.split('.').collect();

    match parts.len() {
        1 => {
            // No decimal point
            let whole: u128 = parts[0].parse().context("Invalid number")?;
            let multiplier = U256::from(10u128.pow(decimals as u32));
            Ok(U256::from(whole) * multiplier)
        }
        2 => {
            // Has decimal point
            let whole: u128 = if parts[0].is_empty() {
                0
            } else {
                parts[0].parse().context("Invalid number")?
            };

            let frac_str = parts[1];
            if frac_str.len() > decimals as usize {
                anyhow::bail!("Too many decimal places (max {})", decimals);
            }

            // Pad fractional part to full decimals
            let frac_padded = format!("{:0<width$}", frac_str, width = decimals as usize);
            let frac: u128 = frac_padded.parse().context("Invalid decimal")?;

            let multiplier = U256::from(10u128.pow(decimals as u32));
            Ok(U256::from(whole) * multiplier + U256::from(frac))
        }
        _ => anyhow::bail!("Invalid number format"),
    }
}

fn format_eth(wei: U256) -> String {
    crate::erc20::format_token_amount(wei, 18)
}

fn create_error_csv(
    group: &SlaveGroup,
    failed_batch_idx: usize,
    batches: &[&[SlaveWallet]],
    token_symbol: &str,
) -> Result<()> {
    let error_csv_path = format!(
        "error_funding_{}_{}.csv",
        group.name,
        chrono::Utc::now().timestamp()
    );

    let mut error_wtr = Writer::from_path(&error_csv_path)
        .context("Failed to create error CSV file")?;

    error_wtr.write_record(&["Address", "Token", "Status"])?;

    // Write funded wallets
    for batch in batches.iter().take(failed_batch_idx) {
        for wallet in batch.iter() {
            error_wtr.write_record(&[&wallet.address, token_symbol, "FUNDED"])?;
        }
    }

    // Write unfunded wallets
    for batch in batches.iter().skip(failed_batch_idx) {
        for wallet in batch.iter() {
            error_wtr.write_record(&[&wallet.address, token_symbol, "NOT FUNDED"])?;
        }
    }

    error_wtr.flush()?;

    println!("\n  Error details written to: {}", error_csv_path);

    Ok(())
}
