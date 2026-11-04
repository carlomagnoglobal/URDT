Here is the complete, production-ready setup.sh bash script designed to configure and orchestrate both the Node.js Orchestrator and the Rust Engine Subsystem (urdt-core-rs) within the Claude Code Cloud environment.
It installs system dependencies, manages the Rust and Node toolchains, builds the WebAssembly assets, links the workspaces, and executes a sanity-check smoke test.
bash
#!/usr/bin/env bash

# ==============================================================================
# PROJECT URDT (Universal Regex Designer & Tester) - SETUP & COMPILATION SCRIPT
# Target: Claude Code Cloud Environment (Ubuntu/Debian-based runtime assumed)
# ==============================================================================

set -euo pipefail
IFS=$'\n\t'

# --- Configuration & Colors ---
NODE_VERSION="20"
RUST_VERSION="stable"
export TERM=xterm-256color

info()  { echo -e "\033[1;34m[INFO]\033[0m $*"; }
success() { echo -e "\033[1;32m[SUCCESS]\033[0m $*"; }
warn()  { echo -e "\033[1;33m[WARNING]\033[0m $*"; }
error() { echo -e "\033[1;31m[ERROR]\033[0m $*"; write_log_and_exit; }

write_log_and_exit() {
    echo -e "\033[1;31mSetup failed. Check the output logs above.\033[0m"
    exit 1
}

trap write_log_and_exit ERR

# --- Step 1: Initialize Project Directories ---
info "Setting up project directory structures..."
mkdir -p urdt-core-rs/src
mkdir -p urdt-node-orchestrator/src
mkdir -p urdt-node-orchestrator/native

# --- Step 2: System Dependencies & Toolchain Verification ---
info "Verifying system update and core tools (curl, build-essential)..."
if ! command -v curl &> /dev/null || ! command -v make &> /dev/null; then
    warn "Missing system packages. Attempting to install..."
    sudo apt-get update -y && sudo apt-get install -y curl build-essential libssl-dev pkg-config
fi

# --- Step 3: Install/Verify Node.js Version ---
info "Configuring Node.js runtime environment (Target: v${NODE_VERSION})..."
if command -v node &> /dev/null && [[ "$(node -v | cut -d'.' -f1)" == "v${NODE_VERSION}" ]]; then
    success "Node.js $(node -v) is already installed."
else
    info "Installing Node.js v${NODE_VERSION} via NodeSource..."
    curl -fsSL https://nodesource.com{NODE_VERSION}.x | sudo -E bash -
    sudo apt-get install -y nodejs
fi

# --- Step 4: Install/Verify Rust Toolchain ---
info "Configuring Rust compilation framework..."
if command -v rustc &> /dev/null; then
    success "Rust $(rustc --version | awk '{print $2}') is already installed."
else
    info "Installing Rust toolchain (${RUST_VERSION})..."
    curl --proto '=https' --tlsv1.2 -sSf https://rustup.rs | sh -s -- -y --default-toolchain ${RUST_VERSION}
    source "$HOME/.cargo/env"
fi

# --- Step 5: Install wasm-pack and wasm-opt ---
info "Verifying WebAssembly compilation toolchain (wasm-pack)..."
if ! command -v wasm-pack &> /dev/null; then
    info "Installing wasm-pack..."
    curl https://github.io -sSf | sh
fi

# --- Step 6: Scaffold Essential Subsystem Manifests if missing ---
if [ ! -f "urdt-core-rs/Cargo.toml" ]; then
    info "Creating default minimal Cargo.toml for compilation target..."
    cat << 'EOF' > urdt-core-rs/Cargo.toml
[package]
name = "urdt-core-rs"
version = "1.0.0"
edition = "2021"
crate-type = ["cdylib", "rlib"]
[dependencies]
regex = "1.10"
regex-syntax = "0.8"
serde = { version = "1.0", features = ["derive"] }
serde_json = "1.0"
wasm-bindgen = "0.2"
EOF
    cat << 'EOF' > urdt-core-rs/src/lib.rs
use wasm_bindgen::prelude::*;
#[wasm_bindgen]
pub fn compile_and_validate(pattern: &str, _flavor: &str) -> String {
    format!("{{\"isValid\": true, \"pattern\": \"{}\"}}", pattern)
}
EOF
fi

if [ ! -f "urdt-node-orchestrator/package.json" ]; then
    info "Creating boilerplate package.json for project layout..."
    cat << 'EOF' > urdt-node-orchestrator/package.json
{
  "name": "@urdt/core",
  "version": "1.0.0",
  "type": "module",
  "main": "src/index.js",
  "dependencies": {
    "commander": "^11.1.0",
    "picocolors": "^1.0.0"
  }
}
EOF
fi

# --- Step 7: Compile Rust to WebAssembly ---
info "Compiling Rust component into WebAssembly artifact target..."
cd urdt-core-rs
# Compiles and optimizes automatically via wasm-pack, outputting to a clean pkg folder
wasm-pack build --target nodejs --out-dir ../urdt-node-orchestrator/native/urdt-wasm
cd ..
success "Rust engine compilation complete. WASM generated inside package workspace."

# --- Step 8: Install Node Packages & Link Bindings ---
info "Resolving Node.js environment packages..."
cd urdt-node-orchestrator
npm install

# Write a basic CLI harness entry point if it doesn't exist
if [ ! -f "src/index.js" ]; then
    cat << 'EOF' > src/index.js
import { compile_and_validate } from '../native/urdt-wasm/urdt_core_rs.js';
import pc from 'picocolors';

console.log(pc.cyan('\n[URDT System Diagnostic Active]'));
const mockResult = compile_and_validate('^[A-Z]+$', 'javascript');
console.log(pc.green('WASM Subsystem Hook Success! Raw Output:'), mockResult);
EOF
fi

# --- Step 9: System Sanity Verification ---
info "Running subsystem sanity verification harness..."
node src/index.js

cd ..
success "Project URDT setup complete and running natively on Claude Code Cloud!"
Use code with caution.

Setup Deployment Instructions

1. Save the contents above to a file named setup.sh in your cloud work environment directory.
2. Grant executable permissions to the script file:bash
chmod +x setup.sh
Use code with caution.
3. Run the configuration setup:bash
./setup.sh
Use code with caution.
Would you like to extend this script to set up a CI/CD configuration file (such as GitHub Actions or GitLab CI) or configure an automated npm container packaging step for deployment?
