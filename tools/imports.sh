#!/bin/bash
# Sorts and merges the Rust imports (architecture.md#conventions), or only
# checks them. The two rules need a nightly rustfmt, a fixed one: another may
# lay code out differently. The rest is stable's `cargo fmt`.
# Usage: bash tools/imports.sh [--check]
nightly=nightly-2026-12-31
rules=group_imports=StdExternalCrate,imports_granularity=Module
cd "$(dirname "$0")/.." || exit 1
if ! cargo +$nightly fmt --version >/dev/null 2>&1; then
    echo "rustfmt is missing: rustup toolchain install $nightly --profile minimal -c rustfmt"
    exit 1
fi
if [ "$1" = --check ]; then
    exec cargo +$nightly fmt --all -- --check --config $rules
fi
cargo +$nightly fmt --all -- --config $rules && cargo fmt --all
