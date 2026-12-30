#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/../../../.." && pwd)"
cd "$ROOT_DIR"

echo "Running GridMat release render benchmarks (4K Flat < 25ms, 4K Full-Shadow < 60ms)..."
cargo run --release -p cuttingmat-cli -- bench --assert-budgets
