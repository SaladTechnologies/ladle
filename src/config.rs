use anyhow::{Context, Result};
use dotenv::dotenv;
use std::env;

#[derive(Debug, Clone)]
pub struct Config {
    pub rpc_url: String,
    pub block_explorer_url: String,
    pub token_addresses: Vec<String>,
    pub disperser_address: Option<String>,
    pub maximum_batch_size: usize,
    pub sweep_batch_size: usize,
    pub gas_price_multiplier: f64,
    pub max_retries: u32,
    pub transaction_timeout: u64,
    pub rpc_rate_limit: u64,
    pub data_dir: String,
}

impl Config {
    pub fn load() -> Result<Self> {
        dotenv().ok();

        let rpc_url = env::var("RPC_URL").context("RPC_URL not set in .env file")?;
        let block_explorer_url =
            env::var("BLOCK_EXPLORER_URL").context("BLOCK_EXPLORER_URL not set in .env file")?;

        let token_addresses_str = env::var("TOKEN_ADDRESSES").unwrap_or_default();
        let token_addresses: Vec<String> = token_addresses_str
            .split(',')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();

        let disperser_address = env::var("DISPERSER_ADDRESS")
            .ok()
            .filter(|s| !s.trim().is_empty());

        let maximum_batch_size = env::var("MAXIMUM_BATCH_SIZE")
            .unwrap_or_else(|_| "500".to_string())
            .parse()
            .context("MAXIMUM_BATCH_SIZE must be a valid number")?;

        let sweep_batch_size = env::var("SWEEP_BATCH_SIZE")
            .unwrap_or_else(|_| "10".to_string())
            .parse()
            .context("SWEEP_BATCH_SIZE must be a valid number")?;

        let gas_price_multiplier = env::var("GAS_PRICE_MULTIPLIER")
            .unwrap_or_else(|_| "10".to_string())
            .parse()
            .context("GAS_PRICE_MULTIPLIER must be a valid number")?;

        let max_retries = env::var("MAX_RETRIES")
            .unwrap_or_else(|_| "3".to_string())
            .parse()
            .context("MAX_RETRIES must be a valid number")?;

        let transaction_timeout = env::var("TRANSACTION_TIMEOUT")
            .unwrap_or_else(|_| "120".to_string())
            .parse()
            .context("TRANSACTION_TIMEOUT must be a valid number")?;

        let rpc_rate_limit = env::var("RPC_RATE_LIMIT")
            .unwrap_or_else(|_| "5".to_string())
            .parse()
            .context("RPC_RATE_LIMIT must be a valid number")?;

        let data_dir = env::var("DATA_DIR").unwrap_or_else(|_| "./data".to_string());

        Ok(Config {
            rpc_url,
            block_explorer_url,
            token_addresses,
            disperser_address,
            maximum_batch_size,
            sweep_batch_size,
            gas_price_multiplier,
            max_retries,
            transaction_timeout,
            rpc_rate_limit,
            data_dir,
        })
    }

    pub fn get_tx_link(&self, tx_hash: &str) -> String {
        self.block_explorer_url.replace("{tx}", tx_hash)
    }
}
