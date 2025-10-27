use alloy::network::Network;
use alloy::primitives::{Address, U256};
use alloy::providers::Provider;
use alloy::sol;
use alloy::transports::Transport;
use anyhow::{Context, Result};

// Define ERC-20 contract interface using sol! macro
sol! {
    #[sol(rpc)]
    interface IERC20 {
        function balanceOf(address account) external view returns (uint256);
        function decimals() external view returns (uint8);
        function symbol() external view returns (string);
        function transfer(address to, uint256 amount) external returns (bool);
        function approve(address spender, uint256 amount) external returns (bool);
    }
}

#[derive(Debug, Clone)]
pub struct TokenInfo {
    pub symbol: String,
    pub decimals: u8,
}

pub async fn get_token_info<T, P, N>(
    token_address: &str,
    provider: &P,
) -> Result<TokenInfo>
where
    T: Transport + Clone,
    P: Provider<T, N>,
    N: Network,
{
    let address: Address = token_address.parse().context("Invalid token address")?;
    let contract = IERC20::new(address, provider);

    let symbol = contract
        .symbol()
        .call()
        .await
        .context("Failed to fetch token symbol")?
        ._0;

    let decimals = contract
        .decimals()
        .call()
        .await
        .context("Failed to fetch token decimals")?
        ._0;

    Ok(TokenInfo {
        symbol,
        decimals,
    })
}

pub async fn get_token_balance<T, P, N>(
    token_address: &str,
    wallet_address: &str,
    provider: &P,
) -> Result<U256>
where
    T: Transport + Clone,
    P: Provider<T, N>,
    N: Network,
{
    let token_addr: Address = token_address.parse().context("Invalid token address")?;
    let wallet_addr: Address = wallet_address.parse().context("Invalid wallet address")?;

    let contract = IERC20::new(token_addr, provider);
    let balance = contract
        .balanceOf(wallet_addr)
        .call()
        .await
        .context("Failed to fetch token balance")?
        ._0;

    Ok(balance)
}

pub fn format_token_amount(amount: U256, decimals: u8) -> String {
    let divisor = U256::from(10u128.pow(decimals as u32));
    let whole = amount / divisor;
    let remainder = amount % divisor;

    if remainder.is_zero() {
        format!("{}", whole)
    } else {
        let remainder_str = format!("{:0width$}", remainder, width = decimals as usize);
        let trimmed = remainder_str.trim_end_matches('0');
        format!("{}.{}", whole, trimmed)
    }
}
