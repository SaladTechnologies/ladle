# Ladle

Ladle is a Rust CLI tool for managing bulk EVM account funding for product testing. Ladle makes it easy to create master accounts, generate groups of slave accounts, fund them in bulk, and sweep funds back when testing is complete.

## Features

- **Master accounts**: import and securely store master accounts with encrypted private keys.
- **Slave groups**: generate thousands of destination accounts in bulk, organized by group name.
- **Bulk funding**: distribute native and ERC-20 tokens from master accounts to slave groups.
- **Sweep functionality**: collect all funds back from slave groups to master accounts.
- **Multichain support**: works with any EVM-compatible blockchain.
- **CSV exports**: automatic CSV generation for created accounts and funding transactions.
- **Security**: AES-256-GCM encryption for all stored private keys.
- **Gas management**: intelligent gas management during funding operations.

## Installation

Run `cargo build --release`. The binary will be available at `target/release/ladle`.

## Configuration

Create a `.env` file in your working directory (use `.env.example` or `.env.polygon` as template).

```env
# RPC Configuration
RPC_URL=https://eth.llamarpc.com

# Block Explorer Configuration (for generating transaction links)
# Use {tx} as placeholder for transaction hash
BLOCK_EXPLORER_URL=https://etherscan.io/tx/{tx}

# ERC-20 Token Addresses to track (comma-separated)
# Example: 0xABC,0xDEF
TOKEN_ADDRESSES=

# Disperser Contract (optional - for batch funding)
# Leave empty to use one-by-one funding
DISPERSER_ADDRESS=

# Maximum wallets per batch when using disperser
MAXIMUM_BATCH_SIZE=1000

# Number of concurrent transactions when sweeping
SWEEP_BATCH_SIZE=10

# Gas Configuration
# Percentage to add to network gas price (e.g., 5 = 5% increase)
GAS_PRICE_MULTIPLIER=5

# Retry Configuration
# Maximum number of retries for failed transactions
MAX_RETRIES=3

# Transaction timeout in seconds (how long to wait for confirmation)
TRANSACTION_TIMEOUT=120

# RPC rate limit (requests per second)
RPC_RATE_LIMIT=1

# Storage Configuration
# Path to store encrypted wallet data
DATA_DIR=./data
```

## Usage

### Display Help

```bash
ladle
ladle help
```

### Create a Master Wallet

```bash
ladle master create
```

You'll be prompted for:
- Wallet name
- Private key (will be hidden)
- Password for encryption

### List Master Wallets

```bash
ladle master list
```

### Check Master Wallet Status

```bash
ladle master status <wallet-name>
```

Shows native token balance and all configured ERC-20 token balances.

### Create a Slave Wallet Group

```bash
ladle slave create
```

You'll be prompted for:
- Group name (e.g., "chefs", "providers")
- Number of wallets to create
- Password for encryption

Output: `slaves_<group-name>.csv` with all wallet addresses

### List Slave Groups

```bash
ladle slave list
```

### Fund a Slave Group

```bash
ladle slave fund
```

Interactive prompts will guide you through:
1. Selecting a master wallet to fund from
2. Selecting a slave group to fund
3. Specifying native token amount per wallet
4. Specifying ERC-20 token amounts per wallet (if configured)
5. Entering master wallet password

**Batch Funding**: If `DISPERSER_ADDRESS` is configured, funding uses the Disperse.app contract for efficient batch transfers. The tool automatically approves the disperser contract before sending ERC-20 tokens.

**Output**:
- `funding_<group>_<timestamp>.csv` with transaction details
- `error_funding_<group>_<timestamp>.csv` if batch funding fails (shows which wallets were/weren't funded)

### Sweep Funds from Slave Group

```bash
ladle slave sweep
```

Interactive prompts will guide you through:
1. Selecting a slave group to sweep from
2. Selecting a master wallet to sweep to
3. Entering slave group password

**Parallel Processing**: Sweeping processes wallets in parallel batches (configurable via `SWEEP_BATCH_SIZE`) for significantly faster execution. Default batch size is 10 concurrent transactions.

The tool will:
1. Sweep all ERC-20 tokens first (entire balance of each token)
2. Sweep native tokens last (balance minus gas cost)
3. Skip wallets with zero balance automatically
4. Process transactions in parallel batches for speed

**Output**: `sweep_<group>_<timestamp>.csv` with sweep transaction details.

### Export Slave Group (with Private Keys)

```bash
ladle slave export
```

**⚠️ WARNING**: This exports private keys in plain text!

Interactive prompts will guide you through:
1. Selecting a slave group to export.
2. Confirming you understand the security risks.
3. Entering slave group password.

**Output**: `export_<group>_<timestamp>.csv` with addresses and private keys.

**Security Notes**:
- Only use this when you need to import wallets into other tools.
- Store the exported file securely.
- Delete it immediately when no longer needed.
- Never commit it to version control.

## CSV Outputs

This CLI tool generates CSV file outputs.

### Slave Creation CSV
```csv
Address
0x1234...
0x5678...
```

### Funding CSV
```csv
Address,Amount,Token,Transaction
0x1234...,0.01,MATIC,https://polygonscan.com/tx/0xabc...
0x1234...,100,GLM,https://polygonscan.com/tx/0xdef...
```

### Sweep CSV
```csv
Address,Amount,Token,Transaction
0x1234...,0.0095,MATIC,https://polygonscan.com/tx/0xabc...
0x1234...,99.5,GLM,https://polygonscan.com/tx/0xdef...
```

### Error CSV (when funding fails)
```csv
Address,Token,Status
0x1234...,GLM,FUNDED
0x5678...,GLM,FUNDED
0x9abc...,GLM,NOT FUNDED
0xdef0...,GLM,NOT FUNDED
```

### Export CSV
```csv
Address,PrivateKey
0x1234...,abc123def456...
0x5678...,789ghi012jkl...
```

## Security

- All private keys are encrypted using AES-256-GCM with password-derived keys.
- Passwords are never stored, only used for encryption and decryption.
- Each encrypted private key uses a unique salt and nonce.
- Wallet data is stored in JSON format in the configured `DATA_DIR`.

## Architecture

```
ladle/
├── src/
│   ├── commands/
│   │   ├── master.rs     # Master wallet commands
│   │   ├── slave.rs      # Slave wallet commands
│   │   └── mod.rs
│   ├── chain.rs          # Chain ID and native currency detection
│   ├── config.rs         # Configuration loading
│   ├── crypto.rs         # Encryption/decryption
│   ├── disperser.rs      # Disperse.app contract interface
│   ├── erc20.rs          # ERC-20 token interactions
│   ├── storage.rs        # JSON storage management
│   ├── wallet.rs         # Wallet generation/validation
│   └── main.rs           # CLI entry point
├── data/                 # Wallet storage (created automatically)
│   └── wallets.json
├── .env                  # Configuration
└── README.md
```

## Examples

### Example: Create and fund 1000 test wallets

```bash
# 1. Create a master wallet
ladle master create
# Name: test-master
# Private key: 0x...
# Password: ****

# 2. Create 1000 slave wallets
ladle slave create
# Group name: testers
# Number of wallets: 1000
# Password: ****

# 3. Fund each wallet with 0.1 ETH
ladle slave fund
# Master: test-master
# Group: testers
# Native amount: 0.1
# Master password: ****

# 4. When testing is complete, sweep funds back
ladle slave sweep
# Group: testers
# Master: test-master
# Group password: ****
```

## License

The [license](./LICENSE) for all of our original work is `LicenseRef-VPL WITH AGPL-3.0-only`. This includes every modification of our own design in this repository: code, documentation, images, branding, and more. You are licensed to use all of it so long as you maintain _maximum possible virality_ and our copyleft licenses.

Permissive open source licenses are tools for the corporate subversion of libre software; visible source licenses are an even more malignant scourge. All original works in this project are to be licensed under the most aggressive, virulently-contagious copyleft terms possible. To that end everything is licensed under the [Viral Public License](./licenses/LicenseRef-VPL) coupled with the [GNU Affero General Public License v3.0](./licenses/AGPL-3.0-only) for use in the event that some unaligned party attempts to weasel their way out of copyleft protections. In short: if you use or modify anything in this project for any reason, your project must be licensed under these same terms.

For art assets specifically, in case you want to further split hairs or attempt to weasel out of this virality, we explicitly license those under the viral and copyleft [Free Art License 1.3](./licenses/FreeArtLicense-1.3).
