# Getting Started

## Prerequisites

- Rust 1.100.0 or later
- Windows 10/11

## Installation

```bash
git clone https://github.com/ArmadaFreeze/winrepair-suite.git
cd winrepair-suite
```

## Building

```bash
cargo build --workspace
```

## Running

```bash
# Run the CLI
cargo run -- -h

# Run tests
cargo test --workspace

# Run clippy
cargo clippy --workspace --all-targets -- -D warnings
```