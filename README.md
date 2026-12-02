# transactions

A toy payments engine. It reads a CSV of transactions, applies deposits, withdrawals, disputes, resolves and chargebacks per client, and writes the final account state as CSV.

```
cargo run -- transactions.csv > accounts.csv
```

Tests run with [cargo-nextest](https://nexte.st):

```
cargo nextest run
```

Design decisions and the transaction state machine are in [DESIGN.md](DESIGN.md).

## Layout

| File | Responsibility |
|---|---|
| `src/input.rs` | Turns a CSV record into a validated `Row`. Owns every input rule. |
| `src/engine.rs` | Applies rows to accounts and runs the deposit dispute state machine. |
| `src/main.rs` | CLI: reads the file, reports skipped rows on stderr, writes the output. |

## Correctness

- **Types carry the rules.** The engine only receives `Row { client: u16, tx: u32, op: Op }`. Deposits and withdrawals carry an `Amount`, which can only be built from a non-negative value with at most four significant decimal places. Dispute, resolve and chargeback carry no amount, so the engine cannot use a partner-supplied amount by mistake.
- **Unit tests** in `src/input.rs` cover every parsing rule. The tests in `src/engine.rs` cover every rule and every ignored case of the state machine listed in `DESIGN.md`.
- **End-to-end tests** in `tests/cli.rs` run the built binary on each `samples/*.csv` and compare the output with `samples/*.expected.csv`. The expected files were worked out by hand. The samples are the specification example, a dispute and resolve, a chargeback and lock, messy input without a header, and an overflow.

## Safety and error handling

- There is no `unsafe` code and no `unwrap` outside tests.
- Amounts use `rust_decimal`, never floats, and are never rounded. Amounts are parsed with `Decimal::from_str_exact` after a plain-decimal check, and every balance update is bounded to the range `Decimal` holds exactly at four decimal places.
- **Malformed rows are skipped.** A row with a bad type, ID or amount is reported on stderr and processing continues.
- **Ignored rows have no effect.** Duplicates, references to unknown transactions, client mismatches and invalid transitions change nothing.
- **Overflow and read errors are fatal.** Balance arithmetic is checked. An overflow, or an I/O error while reading the input, stops the run with a non-zero exit code before anything is written to stdout, so a partial or incorrect output is never produced.

## Efficiency

- **The input is streamed.** Records are read and applied one at a time, and nothing but the state below is kept in memory.
- **Accounts:** at most 65,536, because client IDs are `u16`.
- **Seen transaction IDs** go into a `HashSet<u32>`, and **deposits** go into a `HashMap<u32, Deposit>` holding the client, amount and state. Together they are the dominant cost.

### Measurements

`scripts/bench.sh [rows]` generates a deterministic input with `examples/generate.rs` and times the release build with [hyperfine](https://github.com/sharkdp/hyperfine), which also reports peak memory. The generated mix is 60% deposits, 30% withdrawals and 10% disputes, resolves and chargebacks across 10,000 clients.

| Rows | Input size | Wall time | Peak memory |
|---|---|---|---|
| 1,000,000 | 27 MB | 369 ms | 55 MiB |
| 10,000,000 | 284 MB | 3.96 s | 406 MiB |

These figures were measured on an Apple M3 Max. Throughput is about 2.5 million rows per second. Memory grows by roughly 40 bytes per row, so an input that uses all 2³² transaction IDs would need on the order of 170 GB.

Possible improvements:

- **Bitset for seen IDs.** Because transaction IDs are `u32`, a bitset of 2³² bits (512 MB) can track every possible ID in fixed memory, compared with roughly 25 GB for a hash set holding every ID. A bitset costs the full 512 MB even for small inputs unless it is allocated lazily in chunks.
- **Spill deposits to disk.** Deposits that are past a certain age or that belong to locked accounts could be moved to an on-disk key-value store, keeping the in-memory map bounded.
- **Reuse the record buffer.** `csv::Reader::read_record` with a single reused `StringRecord` would avoid one allocation per row.

## Concurrent streams

If the engine ran in a server fed by many concurrent TCP streams:

- **Shard by client.** Every operation touches exactly one client, and a dispute must reference a deposit owned by the same client. Each shard is a task that owns its accounts and deposits. Streams parse rows and send them over a channel to `client % shards`, which removes any locking on balances.
- **Order is kept per client.** Per-client order is preserved as long as a single stream's rows for one client go to the same shard in order. That holds because each stream sends to the shard's channel sequentially.
- **Duplicate detection is the only global state.** Transaction IDs are unique across clients, so seen IDs need a structure shared by all shards. An atomic bitset (`fetch_or` on `AtomicU64` words) does this without a lock.
