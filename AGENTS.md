# AGENTS.md

Repository instructions for Codex, Cursor, Copilot, and other coding agents.

## Commands

Verify all changes with:

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
cargo run -- check . --strict
cargo run -- budget .
```

## Key Files

- `src/lib.rs` — command runner (`check`, `budget`, `audit`, `init`)
- `src/discovery.rs` — auto-discovery of agent instruction files
- `src/rules/mod.rs` — deterministic rule engine (`RL001`–`RL007`)
- `src/ai.rs` — optional Anthropic / OpenAI semantic audit (requires `ANTHROPIC_API_KEY` or `OPENAI_API_KEY`)
- `src/output.rs` — `text`, `json`, and SARIF 2.1.0 formatters
- `tests/integration_tests.rs` — CLI integration test suite

## Guidelines

- Follow `rustfmt` (4 spaces indentation) and keep `cargo clippy --all-targets -- -D warnings` clean.
- Do not introduce silent fallbacks or mocked API responses.
- Keep deterministic checks offline and fast (<50ms on typical repos).
- Keep `AGENTS.md` and `CLAUDE.md` consistent with each other.
