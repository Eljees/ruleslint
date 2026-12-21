# CLAUDE.md

Instructions for AI coding agents working on `ruleslint`.

## Build & Verification

Run the full check suite before committing:

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
cargo run -- check . --strict
cargo run -- budget .
```

## Project Layout

- `src/main.rs` and `src/lib.rs` — CLI entrypoint and command orchestration
- `src/cli.rs` — `clap` argument definitions
- `src/config.rs` — `.ruleslint.toml` parsing and defaults
- `src/discovery.rs` — instruction file discovery (`CLAUDE.md`, `AGENTS.md`, `.cursorrules`, `SKILL.md`, etc.)
- `src/tokens.rs` — deterministic token estimator
- `src/rules/mod.rs` — rule registry (`RL001`–`RL006`)
- `src/ai.rs` — optional Anthropic / OpenAI semantic audit
- `src/output.rs` — `text`, `json`, and SARIF 2.1.0 output formatters
- `tests/integration_tests.rs` — end-to-end CLI tests

## Conventions

- Rust edition 2021, 4 spaces indentation (`rustfmt` defaults).
- Zero silent fallbacks: missing API keys or unreadable explicit configs must return a clear non-zero error.
- Keep deterministic rules (`RL001`–`RL006`) fast, offline, and free of network calls.
- Keep `CLAUDE.md` and `AGENTS.md` aligned on build commands and conventions.
