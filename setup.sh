#!/usr/bin/env bash

# ==============================================================================
# PROJECT URDT (Universal Regex Designer & Tester) - SETUP & COMPILATION SCRIPT
# Target: Claude Code Cloud Environment (Ubuntu/Debian-based runtime assumed)
# ==============================================================================

set -euo pipefail
IFS=$'\n\t'

# --- Configuration & Colors ---
NODE_MAJOR="20"
RUST_VERSION="stable"
export TERM=xterm-256color

# Make cargo-installed binaries visible to this script
export PATH="$HOME/.cargo/bin:$PATH"

info()    { echo -e "\033[1;34m[INFO]\033[0m $*"; }
success() { echo -e "\033[1;32m[SUCCESS]\033[0m $*"; }
warn()    { echo -e "\033[1;33m[WARNING]\033[0m $*"; }

fail() {
    echo -e "\033[1;31m[ERROR]\033[0m $*"
    echo -e "\033[1;31mSetup failed. Check the output logs above.\033[0m"
    exit 1
}

trap 'fail "Unexpected error on line $LINENO"' ERR

# --- Step 1: Initialize Project Directories ---
info "Setting up project directory structures..."
mkdir -p urdt-core-rs/src
mkdir -p urdt-node-orchestrator/src
mkdir -p urdt-node-orchestrator/native

# --- Step 2: System Dependencies ---
info "Verifying system tools (curl, make, build-essential)..."
if ! command -v curl &> /dev/null || ! command -v make &> /dev/null; then
    warn "Missing system packages. Attempting to install..."
    sudo apt-get update -y && sudo apt-get install -y curl build-essential libssl-dev pkg-config
fi

# --- Step 3: Node.js (any v20+ satisfies the spec: ^20.0.0) ---
info "Checking Node.js runtime (requires v${NODE_MAJOR}+)..."
if command -v node &> /dev/null && [[ "$(node -v | sed 's/^v//' | cut -d. -f1)" -ge "$NODE_MAJOR" ]]; then
    success "Node.js $(node -v) is already installed."
else
    info "Installing Node.js ${NODE_MAJOR}.x via NodeSource..."
    curl -fsSL "https://deb.nodesource.com/setup_${NODE_MAJOR}.x" | sudo -E bash -
    sudo apt-get install -y nodejs
fi

# --- Step 4: Rust Toolchain ---
info "Configuring Rust compilation framework..."
if command -v rustc &> /dev/null && command -v cargo &> /dev/null; then
    success "Rust $(rustc --version | awk '{print $2}') is already installed."
else
    info "Installing Rust toolchain (${RUST_VERSION})..."
    curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --default-toolchain "${RUST_VERSION}"
    # shellcheck disable=SC1091
    source "$HOME/.cargo/env"
fi

# --- Step 5: wasm-pack ---
info "Verifying WebAssembly compilation toolchain (wasm-pack)..."
if ! command -v wasm-pack &> /dev/null; then
    info "Installing wasm-pack..."
    if ! curl -fsSL https://rustwasm.github.io/wasm-pack/installer/init.sh | sh; then
        warn "Official installer unreachable; falling back to cargo install."
        cargo install wasm-pack --locked
    fi
fi

# wasm-pack runs wasm-opt to shrink the .wasm (spec: -Oz, under 1.5MB). Its
# downloader fetches binaryen from GitHub, which may be blocked, so install
# wasm-opt from the npm "binaryen" package instead (npm registry is reachable).
if ! command -v wasm-opt &> /dev/null; then
    info "Installing wasm-opt via npm (binaryen)..."
    npm install -g binaryen@118
fi

# --- Step 5b: Engine toolchains (WASI for PCRE2, .NET SDK) ---
# PCRE2 is compiled to WebAssembly from the sources bundled in pcre2-sys, so
# every machine runs the same version. That needs clang, the WASI C library
# and the Rust wasm32-wasip1 target.
if ! dpkg -s wasi-libc libclang-rt-dev-wasm32 llvm &> /dev/null || ! command -v clang &> /dev/null; then
    info "Installing the WASI C toolchain (clang, llvm-ar, wasi-libc)..."
    sudo apt-get update -y && sudo apt-get install -y clang lld llvm wasi-libc libclang-rt-dev-wasm32
fi
rustup target add wasm32-wasip1
if ! command -v dotnet &> /dev/null; then
    info "Installing .NET SDK 8 from Microsoft's package repository..."
    # shellcheck disable=SC1091
    . /etc/os-release
    curl -fsSL -o /tmp/packages-microsoft-prod.deb \
        "https://packages.microsoft.com/config/ubuntu/${VERSION_ID}/packages-microsoft-prod.deb"
    sudo dpkg -i /tmp/packages-microsoft-prod.deb
    sudo apt-get update -y && sudo apt-get install -y dotnet-sdk-8.0
fi

# ICU's regex (the icu flavor) is built against the system's libicu.
if ! pkg-config --exists icu-i18n 2> /dev/null; then
    info "Installing the ICU development files (libicu-dev)..."
    sudo apt-get update -y && sudo apt-get install -y libicu-dev pkg-config
fi

# --- Step 5c: Perl runtime for the Perl engine (core modules JSON::PP and Encode) ---
if ! perl -MJSON::PP -MEncode -e 1 &> /dev/null; then
    info "Installing Perl runtime..."
    sudo apt-get update -y && sudo apt-get install -y perl
fi

# --- Step 5d: Java 21, Go, Ruby and Emacs for the Java, Go, Ruby and Emacs engines ---
MISSING_PKGS=()
command -v javac &> /dev/null || MISSING_PKGS+=(openjdk-21-jdk-headless)
command -v go &> /dev/null || MISSING_PKGS+=(golang-go)
command -v ruby &> /dev/null || MISSING_PKGS+=(ruby)
command -v emacs &> /dev/null || MISSING_PKGS+=(emacs-nox)
if [ "${#MISSING_PKGS[@]}" -gt 0 ]; then
    info "Installing engine runtimes: ${MISSING_PKGS[*]}"
    sudo apt-get update -y && sudo apt-get install -y "${MISSING_PKGS[@]}"
fi

# --- Step 6: Scaffold Essential Subsystem Manifests if missing ---
if [ ! -f "urdt-core-rs/Cargo.toml" ]; then
    info "Creating default minimal Cargo.toml for compilation target..."
    cat << 'EOF' > urdt-core-rs/Cargo.toml
[package]
name = "urdt-core-rs"
version = "1.0.0"
edition = "2021"

[lib]
crate-type = ["cdylib", "rlib"]

[dependencies]
regex = "1.10"
regex-syntax = "0.8"
serde = { version = "1.0", features = ["derive"] }
serde_json = "1.0"
wasm-bindgen = "0.2"

[profile.release]
opt-level = 3
lto = true
codegen-units = 1

[package.metadata.wasm-pack.profile.release]
wasm-opt = ["-Oz"]
EOF
fi

if [ ! -f "urdt-core-rs/src/lib.rs" ]; then
    cat << 'EOF' > urdt-core-rs/src/lib.rs
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
pub fn compile_and_validate(pattern: &str, _flavor: &str) -> String {
    let escaped = pattern.replace('\\', "\\\\").replace('"', "\\\"");
    format!("{{\"isValid\": true, \"pattern\": \"{}\"}}", escaped)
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
info "Compiling Rust component into WebAssembly artifact..."
(
    cd urdt-core-rs
    wasm-pack build --target nodejs --out-dir ../urdt-node-orchestrator/native/urdt-wasm
)
success "Rust engine compilation complete. WASM generated inside package workspace."

# --- Step 8: Node packages ---
info "Resolving Node.js environment packages..."
(
    cd urdt-node-orchestrator
    npm install

    # --- Step 9: Build the PCRE2, POSIX, .NET, Java, C++, ICU and Go helpers ---
    # Same builder the npm package uses (`urdt build-engines`). --strict fails
    # setup if any toolchain is missing.
    info "Building engine helpers..."
    node src/cli.js build-engines --strict

    # --- Step 9a: Sanity check ---
    info "Checking every flavor (urdt doctor)..."
    node src/cli.js doctor
    info "Running subsystem diagnostic..."
    node src/diagnostic.js
)

# --- Step 9b: Tests: Rust core, cross-flavor suite, TypeScript declarations ---
info "Running Rust engine unit tests..."
(cd urdt-core-rs && cargo test)
info "Running cross-flavor test suite..."
(cd urdt-node-orchestrator && npm test)
info "Type-checking the TypeScript declarations..."
(cd urdt-node-orchestrator && npm run typecheck)

success "Project URDT setup complete."
