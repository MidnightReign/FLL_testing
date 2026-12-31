#!/usr/bin/env bash
# Build a static Linux x86_64 binary (runs on any Linux distro/version).
# Run inside WSL Ubuntu from the repo root:   bash deploy/build-linux.sh
# First run installs Rust and the musl toolchain (asks for your WSL password once).
set -euo pipefail

TARGET=x86_64-unknown-linux-musl

if ! command -v musl-gcc >/dev/null; then
  sudo apt-get update
  sudo apt-get install -y build-essential musl-tools
fi
if ! command -v cargo >/dev/null && [ ! -x "$HOME/.cargo/bin/cargo" ]; then
  curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal
fi
# shellcheck disable=SC1091
source "$HOME/.cargo/env"
rustup target add "$TARGET"

# Keep build output out of OneDrive (faster, and avoids syncing gigabytes).
export CARGO_TARGET_DIR="$HOME/waterwatch-target"

# Run the test suite first unless SKIP_TESTS=1.
if [ "${SKIP_TESTS:-0}" != 1 ]; then
  cargo test --quiet
fi
cargo build --release --target "$TARGET"

mkdir -p deploy/out
cp "$CARGO_TARGET_DIR/$TARGET/release/waterwatch" deploy/out/waterwatch
echo
echo "Built: deploy/out/waterwatch"
file deploy/out/waterwatch || true
