# CLAUDE.md

## Code

- No comments. Names and structure explain the code. Exception: a magic value or a non-obvious constraint, one line.
- Small functions, one job each. Prefer early returns over nesting.
- Name things for what they mean in the domain, not how they're implemented.
- Make invalid states unrepresentable: use enums and newtypes over flags and raw primitives.
- Return `Result` for recoverable errors. No `unwrap`/`expect` outside tests.
- No `unsafe`. No new dependencies without a clear need.
- No dead code, speculative abstractions, or options nobody asked for.
- Validate input at the boundary (`src/input.rs`); the engine trusts what it receives.
- Use `rust_decimal` for amounts, never floats.

## Changes

- Keep diffs small and focused. Don't refactor unrelated code.
- Match existing patterns before inventing new ones.
- Every behavior change comes with a test.
- Record non-obvious rules and decisions in `DESIGN.md`, not in code.

## Before finishing

- `cargo fmt`
- `cargo clippy --all-targets -- -D warnings`
- `cargo nextest run`

## Commits

- Conventional commits (`feat:`, `fix:`, `docs:`, `chore:`).
- Describe the change as it stands, for a maintainer with no extra context.
