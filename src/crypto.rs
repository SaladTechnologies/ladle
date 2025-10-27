use aes_gcm::{
    aead::{Aead, KeyInit},
    Aes256Gcm, Nonce,
};
use anyhow::{Context, Result};
use rand::Rng;
use sha2::{Digest, Sha256};

const NONCE_SIZE: usize = 12;

pub fn derive_key(password: &str, salt: &[u8]) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(password.as_bytes());
    hasher.update(salt);
    let result = hasher.finalize();
    let mut key = [0u8; 32];
    key.copy_from_slice(&result);
    key
}

pub fn encrypt_private_key(private_key: &str, password: &str) -> Result<String> {
    // Generate random salt and nonce
    let salt: [u8; 16] = rand::thread_rng().gen();
    let nonce_bytes: [u8; NONCE_SIZE] = rand::thread_rng().gen();

    // Derive encryption key from password
    let key = derive_key(password, &salt);
    let cipher = Aes256Gcm::new_from_slice(&key).context("Failed to create cipher")?;
    let nonce = Nonce::from(nonce_bytes);

    // Encrypt the private key
    let ciphertext = cipher
        .encrypt(&nonce, private_key.as_bytes())
        .map_err(|_| anyhow::anyhow!("Encryption failed"))?;

    // Format: salt (16 bytes) + nonce (12 bytes) + ciphertext
    let mut result = Vec::new();
    result.extend_from_slice(&salt);
    result.extend_from_slice(&nonce_bytes);
    result.extend_from_slice(&ciphertext);

    Ok(hex::encode(result))
}

pub fn decrypt_private_key(encrypted: &str, password: &str) -> Result<String> {
    let data = hex::decode(encrypted).context("Invalid hex encoding")?;

    if data.len() < 16 + NONCE_SIZE {
        anyhow::bail!("Encrypted data too short");
    }

    // Extract salt, nonce, and ciphertext
    let (salt, rest) = data.split_at(16);
    let (nonce_bytes, ciphertext) = rest.split_at(NONCE_SIZE);

    // Derive decryption key from password
    let key = derive_key(password, salt);
    let cipher = Aes256Gcm::new_from_slice(&key).context("Failed to create cipher")?;
    let nonce_array: [u8; NONCE_SIZE] = nonce_bytes.try_into()
        .map_err(|_| anyhow::anyhow!("Invalid nonce size"))?;
    let nonce = Nonce::from(nonce_array);

    // Decrypt
    let plaintext = cipher
        .decrypt(&nonce, ciphertext)
        .map_err(|_| anyhow::anyhow!("Decryption failed - incorrect password or corrupted data"))?;

    String::from_utf8(plaintext).context("Invalid UTF-8 in decrypted data")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_encrypt_decrypt() {
        let private_key = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
        let password = "test_password_123";

        let encrypted = encrypt_private_key(private_key, password).unwrap();
        let decrypted = decrypt_private_key(&encrypted, password).unwrap();

        assert_eq!(private_key, decrypted);
    }

    #[test]
    fn test_wrong_password() {
        let private_key = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
        let password = "test_password_123";

        let encrypted = encrypt_private_key(private_key, password).unwrap();
        let result = decrypt_private_key(&encrypted, "wrong_password");

        assert!(result.is_err());
    }
}
