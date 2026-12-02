#!/usr/bin/env bash
set -euo pipefail

rows="${1:-1000000}"
input="target/bench/${rows}.csv"
bin="target/release/transactions"

cargo build --release --quiet
mkdir -p target/bench
[[ -f "$input" ]] || cargo run --release --quiet --example generate -- "$rows" > "$input"

hyperfine --warmup 1 "$bin $input"

