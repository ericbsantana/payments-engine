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

## Scaling

Seen transaction IDs are kept in a `HashSet<u32>` today. Because transaction IDs are `u32`, a bitset of 2³² bits (512 MB) can track every possible ID in fixed memory, compared with roughly 25 GB for a hash set holding every ID. A bitset costs the full 512 MB even for small inputs unless it is allocated lazily in chunks.
