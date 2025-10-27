use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MasterWallet {
    pub name: String,
    pub address: String,
    pub encrypted_private_key: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SlaveWallet {
    pub address: String,
    pub encrypted_private_key: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SlaveGroup {
    pub name: String,
    pub wallets: Vec<SlaveWallet>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Storage {
    pub masters: HashMap<String, MasterWallet>,
    pub slaves: HashMap<String, SlaveGroup>,
}

impl Storage {
    pub fn load(data_dir: &str) -> Result<Self> {
        let path = Self::get_storage_path(data_dir);

        if !path.exists() {
            return Ok(Storage::default());
        }

        let content = fs::read_to_string(&path)
            .context(format!("Failed to read storage file: {:?}", path))?;
        let storage: Storage = serde_json::from_str(&content)
            .context("Failed to parse storage file")?;

        Ok(storage)
    }

    pub fn save(&self, data_dir: &str) -> Result<()> {
        // Ensure data directory exists
        fs::create_dir_all(data_dir)
            .context(format!("Failed to create data directory: {}", data_dir))?;

        let path = Self::get_storage_path(data_dir);
        let content = serde_json::to_string_pretty(self)
            .context("Failed to serialize storage")?;

        fs::write(&path, content)
            .context(format!("Failed to write storage file: {:?}", path))?;

        Ok(())
    }

    fn get_storage_path(data_dir: &str) -> PathBuf {
        Path::new(data_dir).join("wallets.json")
    }

    pub fn add_master(&mut self, wallet: MasterWallet) -> Result<()> {
        if self.masters.contains_key(&wallet.name) {
            anyhow::bail!("Master wallet with name '{}' already exists", wallet.name);
        }
        self.masters.insert(wallet.name.clone(), wallet);
        Ok(())
    }

    pub fn get_master(&self, name: &str) -> Option<&MasterWallet> {
        self.masters.get(name)
    }

    pub fn list_masters(&self) -> Vec<&MasterWallet> {
        self.masters.values().collect()
    }

    pub fn add_slave_group(&mut self, group: SlaveGroup) -> Result<()> {
        if self.slaves.contains_key(&group.name) {
            anyhow::bail!("Slave group with name '{}' already exists", group.name);
        }
        self.slaves.insert(group.name.clone(), group);
        Ok(())
    }

    pub fn get_slave_group(&self, name: &str) -> Option<&SlaveGroup> {
        self.slaves.get(name)
    }

    pub fn list_slave_groups(&self) -> Vec<&SlaveGroup> {
        self.slaves.values().collect()
    }
}
