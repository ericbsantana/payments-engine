# Design

## Transaction state machine

Only deposits can be disputed, and every stored deposit has its own dispute state. An event that has no matching transition from the current state is ignored.

```mermaid
stateDiagram-v2
    [*] --> Processed: deposit applied
    Processed --> Disputed: dispute
    Disputed --> Resolved: resolve
    Disputed --> ChargedBack: chargeback
    Resolved --> [*]
    ChargedBack --> [*]
```

`Resolved` and `ChargedBack` are terminal. A transaction can be disputed at most once.

## Decisions

- **Transaction storage.** Dispute state is kept in a `HashMap<u32, _>` keyed by transaction ID. It is separate from the account balances.
- **No re-dispute after a resolve.** Resolved is a terminal state. Allowing a resolved transaction to be disputed again would need a dispute history, and nothing in the specification requires one.
- **Client mismatch is ignored.** A dispute, resolve or chargeback whose `client` does not own the referenced transaction is treated as a partner error and dropped. In a production system this would be a serious integrity failure that should be alerted on rather than silently skipped.
- **Available funds may go negative.** If the client has already spent a deposit and that deposit is then disputed, `available` drops below zero. Funds are held in full and are not capped at what is left. The only operation gated on `available` is withdrawal, and its `available >= amount` check blocks withdrawals while the balance is negative. Any future operation gated on `available` must also handle a negative value.
- **Duplicate transaction IDs are ignored.** A deposit or withdrawal that reuses an existing transaction ID is dropped. This is the same treatment as references to unknown transactions.
- **Only deposits are disputable.** The specification's dispute rules (available down, held up, total unchanged) only make sense for funds that are still inside the account. Funds from a completed withdrawal have already left the system, and applying the same rules to them would charge the client a second time.
- **Withdrawal IDs are still recorded.** Withdrawals, including those rejected for insufficient funds or a locked account, are stored by ID only, so a later row that reuses the ID is detected as a duplicate. Disputes that reference a withdrawal are ignored.
- **Locked accounts.** After a chargeback the account rejects new withdrawals and new disputes. Deposits are still accepted, and disputes that are already open can still be resolved or charged back.
- **Columns have a fixed order.** Rows are read by position as `type, client, tx, amount`, and a first row whose `type` field is `type` is treated as the header and skipped.
- **Amounts are validated before the engine.** Parsing produces an `Amount` type that can only hold a valid value, so the engine never handles negative or over-precise amounts.
- **Zero amounts are accepted.** A deposit or withdrawal of `0` is processed and leaves every balance unchanged.
- **Amounts are plain decimals.** An amount is an optional sign, digits and at most one decimal point. Scientific notation (`1e2`), digit separators (`1_000`) and values with more digits than `Decimal` can hold exactly are rejected rather than converted or rounded.
- **Negative amounts are rejected.** The row is dropped and its sign is not corrected. `-0` is treated as zero.
- **More than four significant decimal places are rejected.** Trailing zeros do not count, so `1.50000` is accepted as `1.5`. Otherwise the row is dropped rather than rounded, because rounding at ingestion would let the ledger drift from the partner's records.
- **Only deposits and withdrawals create accounts.** A deposit or withdrawal for an unknown client creates the account, even if the row is then rejected. Dispute, resolve and chargeback rows never create accounts, because they must reference an existing transaction.
- **Overflow aborts the run.** A balance (available, held or total) may not exceed `Decimal::MAX / 10^4` in magnitude, the largest value `Decimal` holds exactly at four decimal places. Past that bound `Decimal` silently drops decimal places, so any result beyond it is treated as an overflow. An overflow means the input is corrupt or malicious, so the program exits with an error instead of writing balances that cannot be trusted.
- **The header row is optional.** Input is accepted with or without a `type, client, tx, amount` header.
- **Out-of-range IDs are malformed rows.** A client outside `u16` or a tx outside `u32` (including negative values) fails to parse and the row is skipped.
- **Deposits on a locked account cannot be disputed.** Deposits are still accepted after a lock, but new disputes are refused, so these deposits are final.
- **Transaction types are case-insensitive.** `Deposit` and `DEPOSIT` are read as `deposit`.
- **Deposits and withdrawals without an amount are ignored.** They are not stored, so a later dispute that references them is treated as a reference to an unknown transaction.
- **Amounts on dispute, resolve and chargeback rows are ignored.** These rows only reference a transaction, and the stored amount is the one that is used.
- **Malformed rows are skipped; overflow and read errors are fatal.** A malformed row is a partner data error that affects only that row, so it is reported on stderr and processing continues. An overflow breaks the input contract and makes every balance suspect, and a read error means the rest of the input is unknown, so both stop the run with a non-zero exit and nothing on stdout.
