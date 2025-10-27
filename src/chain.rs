use alloy::providers::Provider;
use alloy::transports::Transport;
use anyhow::Result;

/// Get the native currency symbol for the current chain
pub async fn get_native_currency_symbol<T, P>(provider: &P) -> Result<String>
where
    T: Transport + Clone,
    P: Provider<T>,
{
    let chain_id = provider.get_chain_id().await?;

    Ok(match chain_id {
        1 => "ETH",           // Ethereum Mainnet
        10 => "ETH",          // Optimism
        56 => "BNB",          // BNB Chain
        100 => "xDAI",        // Gnosis Chain
        137 => "MATIC",       // Polygon
        250 => "FTM",         // Fantom
        8453 => "ETH",        // Base
        42161 => "ETH",       // Arbitrum One
        43114 => "AVAX",      // Avalanche C-Chain
        59144 => "ETH",       // Linea
        81457 => "ETH",       // Blast
        534352 => "ETH",      // Scroll
        11155111 => "ETH",    // Sepolia
        17000 => "ETH",       // Holesky
        _ => "ETH",           // Default to ETH for unknown chains
    }.to_string())
}
