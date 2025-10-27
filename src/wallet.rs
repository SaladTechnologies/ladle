use alloy::signers::local::PrivateKeySigner;
use anyhow::{Context, Result};

pub fn generate_wallet() -> Result<(String, String)> {
    let signer = PrivateKeySigner::random();
    let address = format!("{:?}", signer.address());
    let private_key = hex::encode(signer.to_bytes());
    Ok((address, private_key))
}

pub fn get_address_from_private_key(private_key: &str) -> Result<String> {
    let private_key = private_key.strip_prefix("0x").unwrap_or(private_key);
    let signer: PrivateKeySigner = private_key.parse()
        .context("Invalid private key format")?;
    Ok(format!("{:?}", signer.address()))
}

pub fn validate_private_key(private_key: &str) -> Result<()> {
    let private_key = private_key.strip_prefix("0x").unwrap_or(private_key);
    let _: PrivateKeySigner = private_key.parse()
        .context("Invalid private key format")?;
    Ok(())
}
