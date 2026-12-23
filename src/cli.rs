use std::path::PathBuf;

use clap::{Args, Parser, Subcommand, ValueEnum};

#[derive(Debug, Parser)]
#[command(
    name = "ruleslint",
    version,
    about = "Fast, deterministic linter, drift detector & token-budget auditor for AI agent instruction files",
    long_about = "Fast, deterministic linter, drift detector & token-budget auditor for CLAUDE.md, AGENTS.md, CODEX.md, .cursorrules, .cursor/rules/*.mdc, Copilot instructions, GEMINI.md, and SKILL.md."
)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Command,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Lint agent instruction files with deterministic rules (RL001-RL007)
    Check(CheckArgs),
    /// Show token budget breakdown and % of 200k context window
    Budget(BudgetArgs),
    /// Run optional AI semantic audit via Anthropic or OpenAI API
    Audit(AuditArgs),
    /// Initialize a .ruleslint.toml configuration file
    Init(InitArgs),
    /// Print a shell completion script to stdout
    Completions {
        #[arg(value_enum)]
        shell: CompletionShell,
    },
}

#[derive(Debug, Args)]
pub struct CheckArgs {
    /// Path to repository or directory to check
    #[arg(default_value = ".")]
    pub path: PathBuf,

    /// Output format
    #[arg(long, value_enum, default_value_t = OutputFormat::Text)]
    pub format: OutputFormat,

    /// Maximum total token budget across all instruction files
    #[arg(long)]
    pub max_tokens: Option<usize>,

    /// Maximum token budget for a single instruction file
    #[arg(long)]
    pub max_file_tokens: Option<usize>,

    /// Treat warnings as errors (exit non-zero on warnings)
    #[arg(long)]
    pub strict: bool,

    /// Rule IDs to ignore (e.g. --ignore RL003 --ignore RL006)
    #[arg(long, value_delimiter = ',')]
    pub ignore: Vec<String>,

    /// Path to a custom .ruleslint.toml configuration file
    #[arg(long)]
    pub config: Option<PathBuf>,
}

#[derive(Debug, Args)]
pub struct BudgetArgs {
    /// Path to repository or directory to inspect
    #[arg(default_value = ".")]
    pub path: PathBuf,

    /// Output format
    #[arg(long, value_enum, default_value_t = BudgetFormat::Text)]
    pub format: BudgetFormat,

    /// Path to a custom .ruleslint.toml configuration file
    #[arg(long)]
    pub config: Option<PathBuf>,
}

#[derive(Debug, Args)]
pub struct AuditArgs {
    /// Path to repository or directory to audit
    #[arg(default_value = ".")]
    pub path: PathBuf,

    /// AI provider to use for semantic audit
    #[arg(long, value_enum)]
    pub provider: AiProvider,

    /// Override default model ID for the selected provider
    #[arg(long)]
    pub model: Option<String>,

    /// Path to a custom .ruleslint.toml configuration file
    #[arg(long)]
    pub config: Option<PathBuf>,
}

#[derive(Debug, Args)]
pub struct InitArgs {
    /// Directory where .ruleslint.toml will be created
    #[arg(default_value = ".")]
    pub path: PathBuf,

    /// Overwrite an existing .ruleslint.toml
    #[arg(long)]
    pub force: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum OutputFormat {
    Text,
    Json,
    Sarif,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum BudgetFormat {
    Text,
    Json,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum CompletionShell {
    Bash,
    Zsh,
    Fish,
    #[value(name = "powershell")]
    PowerShell,
}

impl From<CompletionShell> for clap_complete::Shell {
    fn from(shell: CompletionShell) -> Self {
        match shell {
            CompletionShell::Bash => Self::Bash,
            CompletionShell::Zsh => Self::Zsh,
            CompletionShell::Fish => Self::Fish,
            CompletionShell::PowerShell => Self::PowerShell,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum AiProvider {
    Anthropic,
    Openai,
}
