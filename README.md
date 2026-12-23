# ruleslint

[![CI](https://github.com/namnhcntt/ruleslint/actions/workflows/ci.yml/badge.svg)](https://github.com/namnhcntt/ruleslint/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)
[![Rust](https://img.shields.io/badge/rust-2021-orange.svg)](https://www.rust-lang.org/)

**Fast, deterministic linter, drift detector & token-budget auditor for AI coding agent instruction files.**

`ruleslint` statically checks **`CLAUDE.md`**, **`AGENTS.md`**, **`CODEX.md`**, **`.cursorrules`**, **`.cursor/rules/*.mdc`**, **`.github/copilot-instructions.md`**, **`GEMINI.md`**, and **`SKILL.md`** in milliseconds—with zero API keys required—and includes an optional LLM semantic audit via Anthropic or OpenAI.

## Why `ruleslint`?

Teams now maintain 2–10 agent instruction files per repository. Over time they silently rot:
- **Stale file paths** (`src/old-service.ts`) waste agent turns and cause hallucinations.
- **Dead commands** (`npm run test:unit`, `make deploy`) fail mid-session.
- **Bloated prompts** burn 5–15% of every 200k context window on every single turn.
- **Cross-agent drift** (`CLAUDE.md` says `pnpm` + `vitest`, `AGENTS.md` says `npm` + `jest`).
- **Unsafe `SKILL.md` files** slip in missing frontmatter, hidden zero-width Unicode, or `curl ... | bash`.
- **Undocumented env vars** referenced in instructions are missing from `.env.example`.

- **Copy-pasted rules** across nested `CLAUDE.md` / `AGENTS.md` files get loaded (and paid for) twice.

`ruleslint` catches all seven deterministically in a single Rust binary (<50ms on typical repos), with `text`, `json`, and **SARIF 2.1.0** output for CI and GitHub Code Scanning.

---

## Install

### Prebuilt binaries

Each [release](https://github.com/namnhcntt/ruleslint/releases) ships `ruleslint-<tag>-<target>.tar.gz` (`.zip` on Windows) plus `SHA256SUMS.txt`.

| Platform | Target |
| :--- | :--- |
| Linux x86_64 | `x86_64-unknown-linux-gnu` |
| Linux arm64 | `aarch64-unknown-linux-gnu` |
| macOS Intel | `x86_64-apple-darwin` |
| macOS Apple Silicon | `aarch64-apple-darwin` |
| Windows x86_64 | `x86_64-pc-windows-msvc` |

```bash
TAG=v0.2.0
TARGET=aarch64-apple-darwin   # pick from the table above
BASE="https://github.com/namnhcntt/ruleslint/releases/download/$TAG"
curl -fsSLO "$BASE/ruleslint-$TAG-$TARGET.tar.gz"
curl -fsSLO "$BASE/SHA256SUMS.txt"
grep " ruleslint-$TAG-$TARGET.tar.gz$" SHA256SUMS.txt | shasum -a 256 -c -
tar -xzf "ruleslint-$TAG-$TARGET.tar.gz" ./ruleslint
./ruleslint --version
```

### From GitHub (Cargo)
```bash
cargo install --git https://github.com/namnhcntt/ruleslint --tag v0.2.0
```

### Build from source
```bash
git clone https://github.com/namnhcntt/ruleslint.git
cd ruleslint
cargo build --release
./target/release/ruleslint --help
```

### GitHub Action
```yaml
- name: Lint AI agent instructions
  uses: namnhcntt/ruleslint@v0.2.0
  with:
    path: "."
    strict: "false"
```

When pinned to a `vX.Y.Z` tag, the action downloads the checksum-verified prebuilt binary on Linux and macOS runners. Other refs and platforms build from source with Cargo.

### Pre-commit Hook
Add to `.pre-commit-config.yaml`:
```yaml
repos:
  - repo: https://github.com/namnhcntt/ruleslint
    rev: v0.2.0
    hooks:
      - id: ruleslint
```

---

## Quick Start

```bash
# Lint all auto-discovered agent instruction files
ruleslint check .

# Strict mode (treat warnings as errors) + SARIF output for CI
ruleslint check . --strict --format sarif

# Inspect token budget & % of 200k context window
ruleslint budget .

# Create a .ruleslint.toml config file
ruleslint init
```

### Shell completions

`ruleslint completions <SHELL>` writes a script to stdout for `bash`, `zsh`, `fish`, or `powershell`.
For example, generate a Zsh completion file and place it in a directory in your `fpath`:

```bash
ruleslint completions zsh > _ruleslint
```

### Example Output: `ruleslint check`

```text
CLAUDE.md
  L14    error    RL001  Referenced path `src/legacy/auth.ts` does not exist in repository
         hint: Verify the file path `src/legacy/auth.ts` or remove the stale reference.
  L22    error    RL002  Script `test:old` is referenced but not defined in package.json
         hint: Check `scripts` in package.json or update the command referencing `test:old`.
  file   error    RL004  Conflicting package manager directives across agent files: pnpm (CLAUDE.md) vs npm (AGENTS.md)
         hint: Standardize the package manager directive across all agent instruction files.

skills/deploy/SKILL.md
  L9     error    RL005  Unguarded remote pipe-to-shell pattern (`curl|wget ... | sh/bash`) detected
         hint: Download, verify checksum/signature, and inspect scripts before executing.

Checked 3 file(s) (~1420 tokens, 0.71% of 200k context) in 3ms — 4 error(s), 0 warning(s)
```

### Example Output: `ruleslint budget`

```text
FILE        KIND             SIZE    TOKENS    % 200K  BAR
-------------------------------------------------------------------
AGENTS.md   agents          960 B       218    0.11%  [█████████████░░░]
CLAUDE.md   claude         1.2 KB       268    0.13%  [████████████████]
-------------------------------------------------------------------
TOTAL (2 files)            2.1 KB       486    0.24%  [░░░░░░░░░░░░░░░░]
```

---

## Rules Reference (`RL001`–`RL007`)

All 7 rules run deterministically offline with zero API keys:

| Rule | Name | Default Severity | What it checks |
| :--- | :--- | :--- | :--- |
| `RL001` | `broken-path-reference` | `error` | Inline backticked paths (`src/foo.ts`, `./scripts/build.sh`) and local markdown links `[text](path)` that do not exist in the repo. Ignores URLs, anchors, placeholders, and globs matching `>= 1` file. |
| `RL002` | `dead-command-reference` | `error` | Parses `package.json` (`scripts`), `Makefile` (targets), and `Cargo.toml` (`[[bin]]` / package name) and flags `npm run`, `pnpm run`, `yarn`, `make`, and `cargo run --bin` references to nonexistent targets. |
| `RL003` | `token-budget-bloat` | `warning` (`error` > 2x) | Estimates tokens per file and total repo instruction load; reports `%` of a 200k context window against `--max-file-tokens` (default `4000`) and `--max-total-tokens` (default `12000`). |
| `RL004` | `cross-agent-drift` | `error` / `warning` | Detects conflicting directives across `CLAUDE.md`, `AGENTS.md`, `CODEX.md`, `.cursorrules`, `.github/copilot-instructions.md`, `GEMINI.md` (package manager, test runner, indentation) and flags major size divergence. |
| `RL005` | `skill-hygiene-safety` | `error` / `warning` | Validates `SKILL.md` YAML frontmatter (`name`, `description <= 500 chars`), flags hidden/zero-width Unicode characters, and blocks unguarded `curl|wget ... | sh/bash` patterns. |
| `RL006` | `env-var-drift` | `warning` | When `.env.example` exists, flags `$VAR`, `process.env.VAR`, `os.environ["VAR"]`, and `env::var("VAR")` references missing from `.env.example` (ignoring standard system/CI vars). |
| `RL007` | `duplicate-rule-monorepo` | `warning` | Flags a bullet or paragraph repeated in another instruction file, ignoring case, whitespace and list markers. Skips code blocks, headings, frontmatter and text under 40 characters or 6 words. The copy closest to the repo root is treated as canonical. |

---

## Optional AI Semantic Audit (`ruleslint audit`)

For deeper semantic contradictions, redundant prose, and concise rewrite suggestions, run `ruleslint audit` with either **Anthropic** or **OpenAI**:

```bash
# Anthropic (defaults to claude-sonnet-4-20250514)
export ANTHROPIC_API_KEY="sk-ant-..."
ruleslint audit . --provider anthropic

# OpenAI (defaults to gpt-4o-mini)
export OPENAI_API_KEY="sk-..."
ruleslint audit . --provider openai --model gpt-4o
```

If the required API key environment variable is unset, `ruleslint audit` exits immediately with a clear non-zero error (no silent fallbacks).

---

## Configuration (`.ruleslint.toml`)

Generate a starter config with `ruleslint init`:

```toml
max_file_tokens = 4000
max_total_tokens = 12000
context_window = 200000
strict = false
ignore = []
exclude = []
```

---

## Roadmap

- [x] `RL007`: Duplicate rule detection across nested monorepo `CLAUDE.md` / `AGENTS.md` files
- [ ] `ruleslint fix`: Safe auto-fixes for frontmatter scaffolding and broken relative links
- [x] Prebuilt release binaries (macOS / Linux / Windows)
- [ ] Homebrew formula
- [ ] Crates.io publication (`cargo install ruleslint`)

## License

[MIT](LICENSE)
