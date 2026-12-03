# payments-engine

Reads a CSV of deposits, withdrawals, disputes, resolves and chargebacks, and writes each client's final balances as CSV.

```
cargo run -- transactions.csv > accounts.csv
cargo nextest run
```

Every assumption about unclear cases (who can dispute what, locked accounts, duplicates, amount format) is listed in [DESIGN.md](DESIGN.md).

## Code

| File | What it does |
|---|---|
| `src/input.rs` | Turns a CSV record into a validated `Row`. Every input rule lives here. |
| `src/engine.rs` | Applies rows to accounts and runs the per-deposit dispute state machine. |
| `src/main.rs` | Reads the file, reports skipped rows on stderr, writes the output. |

## Types and tests

The engine never sees a string. It gets `Row { client: u16, tx: u32, op: Op }`, and a deposit or withdrawal amount is an `Amount`, which can't be negative or have more than four decimal places. Disputes, resolves and chargebacks have no amount field, so the engine has to use the stored deposit's amount.

`src/input.rs` has a test for each parsing rule, and `src/engine.rs` has one for each transition and each ignored case in DESIGN.md. `tests/cli.rs` runs the binary on each sample in `samples/` and compares the output with its hand-computed `.expected.csv`. `overflow.csv` has no expected file; its test checks for a non-zero exit and empty stdout.

## Errors

A malformed row is reported on stderr and skipped. Rows that are valid but don't apply (duplicate IDs, unknown transactions, the wrong client, a resolve with no open dispute) are dropped silently.

A balance overflow or an I/O error stops the run with a non-zero exit and nothing on stdout, because the balances can no longer be trusted.

Amounts are `rust_decimal` and are never rounded. There's no `unsafe` and no `unwrap` outside tests.

## Memory and scaling

The input is streamed one row at a time. Memory holds the accounts (at most 65,536, since client IDs are `u16`), the set of seen transaction IDs and the stored deposits. 10 million rows take 3.96 s (`scripts/bench.sh 10000000`) and 406 MiB peak RSS (`/usr/bin/time -l`) on an Apple M3 Max. If inputs got close to 2³² transactions, I'd swap the seen-ID set for a 512 MiB bitset and move old deposits to disk.

If this ran as a server fed by many concurrent TCP streams, I'd use tokio for the connections and put each client's account behind its own lock.

Built with Claude Code as a pair-programming assistant; see [AI_USAGE.md](AI_USAGE.md).
