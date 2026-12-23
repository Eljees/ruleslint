# Contributing to `ruleslint`

Thank you for your interest in contributing to `ruleslint`!

## Development Setup

Requirements:
- Rust (stable toolchain with `rustfmt` and `clippy`)

Clone and run the full local check suite:

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
cargo run -- check . --strict
cargo run -- budget .
```

## Architecture

- `src/cli.rs` — `clap` CLI definition (`check`, `budget`, `audit`, `init`)
- `src/config.rs` — `.ruleslint.toml` loader & defaults
- `src/discovery.rs` — auto-discovery of agent instruction files (respecting `.gitignore`)
- `src/tokens.rs` — deterministic token estimator & context window percentage helper
- `src/rules/` — deterministic lint rules (`RL001`–`RL007`)
- `src/ai.rs` — optional Anthropic / OpenAI semantic audit client
- `src/output.rs` — `text`, `json`, and SARIF 2.1.0 formatters
- `tests/integration_tests.rs` — end-to-end CLI tests

## Adding a New Rule

1. Add a submodule under `src/rules/` (e.g. `rl008_<name>.rs`).
2. Register its metadata in `ALL_RULES` and wire it into `run_all_rules` in `src/rules/mod.rs`.
3. Keep rules deterministic, zero-network, and fast (<50ms on typical repos).
4. Add unit/integration tests in `tests/integration_tests.rs` covering both positive findings and false-positive resistance.
5. Document the rule in `README.md`.

## Pull Requests

- Keep PRs focused and small.
- Ensure `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`, and `cargo run -- check . --strict` all pass.
