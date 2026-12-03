# Design

## Dispute state machine

Only deposits can be disputed. Each stored deposit has its own dispute state, kept in a `HashMap<u32, _>` keyed by transaction ID and separate from the account balances. An event with no matching transition from the current state is ignored.

```mermaid
stateDiagram-v2
    [*] --> Processed: deposit applied
    Processed --> Disputed: dispute
    Disputed --> Resolved: resolve
    Disputed --> ChargedBack: chargeback
    Resolved --> [*]
    ChargedBack --> [*]
```

`Resolved` and `ChargedBack` are terminal, so a transaction can be disputed at most once. Letting a resolved transaction be disputed again would need a dispute history, and nothing in the specification asks for one.

## Disputes

- Withdrawals can't be disputed. The specification's dispute rules (available down, held up, total unchanged) assume the funds are still in the account. The money from a completed withdrawal has already left, so applying the same rules to it would charge the client a second time.
- Withdrawals are still recorded by ID, including ones rejected for insufficient funds or a locked account, so a later row that reuses the ID is caught as a duplicate. A dispute that references a withdrawal is ignored.
- A dispute, resolve or chargeback from a client that doesn't own the referenced transaction is dropped as a partner error. In production I'd alert on this instead of skipping it quietly, since it points to a real integrity problem.
- Available funds can go negative. If the client has already spent a deposit and it's then disputed, the full amount is held, not just what's left. Withdrawal is the only operation gated on `available`, and its `available >= amount` check blocks withdrawals while the balance is negative. Any new operation gated on `available` will have to handle a negative value too.
- Dispute, resolve and chargeback rows only reference a transaction. If one carries an amount, it's ignored and the stored deposit's amount is used.
- A deposit or withdrawal with no amount is ignored and not stored, so a later dispute that references it is treated like any other unknown transaction.

## Accounts and transaction IDs

- Only deposits and withdrawals create accounts. A withdrawal for an unknown client creates the account with zero balances, even when it's refused for insufficient funds. A row that fails to parse or reuses a transaction ID creates nothing. Dispute, resolve and chargeback rows never create accounts, because they have to reference an existing transaction.
- A chargeback locks the account, and a locked account is frozen: deposits, withdrawals and new disputes are all refused. The specification says the account should be immediately frozen, and accepting deposits would take in funds that could never be disputed. Refused rows still record their transaction ID, so a later row reusing it is a duplicate.
- Disputes opened before the lock can still be resolved or charged back, so held funds don't stay stuck.
- A deposit or withdrawal that reuses an existing transaction ID is dropped, the same way a reference to an unknown transaction is.

## Input format

- Columns are read by position as `type, client, tx, amount`. The header is optional: if the first row's `type` field is `type`, ignoring case, that row is skipped.
- Transaction types are case-insensitive, so `Deposit` and `DEPOSIT` both read as `deposit`.
- A client outside `u16` or a tx outside `u32` (negative values included) fails to parse, and the row is skipped as malformed.

## Amounts

Parsing produces an `Amount`, a type that can only hold a valid value, so the engine never sees a negative or over-precise amount.

- An amount is an optional sign, digits and at most one decimal point. Scientific notation (`1e2`), digit separators (`1_000`) and values with more digits than `Decimal` can hold exactly are rejected, not converted or rounded.
- Negative amounts are rejected, and the sign isn't flipped. `-0` counts as zero.
- Zero is accepted. A deposit or withdrawal of `0` goes through and leaves every balance unchanged.
- Balances are written without trailing zeros, so `1.0` prints as `1` and `0.0000` as `0`. Arithmetic keeps the larger scale of its operands, and without this the same value could print differently depending on how it was reached.
- More than four decimal places is rejected, but trailing zeros don't count, so `1.50000` is read as `1.5`. I reject instead of rounding because rounding at ingestion would let the ledger drift away from the partner's records.

## Errors

A malformed row is a partner data error that only affects that row. It's reported on stderr and processing continues.

Overflow and read errors stop the run with a non-zero exit and nothing on stdout. A read error means the rest of the input is unknown. An overflow means the input is corrupt or malicious, and after one, every balance is suspect.

A balance (available, held or total) overflows when its magnitude exceeds `Decimal::MAX / 10^4`, the largest value `Decimal` holds exactly at four decimal places. Above that, `Decimal` silently drops decimal places instead of failing, so the engine treats anything past the bound as an overflow.
