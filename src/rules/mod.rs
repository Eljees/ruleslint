pub mod rl001_paths;
pub mod rl002_commands;
pub mod rl003_budget;
pub mod rl004_drift;
pub mod rl005_skill;
pub mod rl006_env;
pub mod rl007_duplicate;

use std::path::PathBuf;

use serde::Serialize;

use crate::config::Config;
use crate::discovery::InstructionFile;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Error,
    Warning,
    Info,
}

impl Severity {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Error => "error",
            Self::Warning => "warning",
            Self::Info => "info",
        }
    }

    pub fn sarif_level(&self) -> &'static str {
        match self {
            Self::Error => "error",
            Self::Warning => "warning",
            Self::Info => "note",
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Diagnostic {
    pub rule_id: String,
    pub rule_name: String,
    pub severity: Severity,
    pub file: String,
    pub line: Option<usize>,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub suggestion: Option<String>,
}

#[derive(Debug, Clone, Copy)]
pub struct RuleMetadata {
    pub id: &'static str,
    pub name: &'static str,
    pub description: &'static str,
}

pub const ALL_RULES: &[RuleMetadata] = &[
    RuleMetadata {
        id: "RL001",
        name: "broken-path-reference",
        description: "Flags backticked file paths and local markdown links that do not exist in the repository.",
    },
    RuleMetadata {
        id: "RL002",
        name: "dead-command-reference",
        description: "Flags npm/pnpm/yarn scripts, Makefile targets, and Cargo bin references that do not exist.",
    },
    RuleMetadata {
        id: "RL003",
        name: "token-budget-bloat",
        description: "Flags instruction files or total repo instruction load exceeding token budget thresholds.",
    },
    RuleMetadata {
        id: "RL004",
        name: "cross-agent-drift",
        description: "Detects conflicting directives or major divergence across multiple agent instruction files.",
    },
    RuleMetadata {
        id: "RL005",
        name: "skill-hygiene-safety",
        description: "Validates SKILL.md YAML frontmatter and flags hidden Unicode or unguarded pipe-to-shell commands.",
    },
    RuleMetadata {
        id: "RL006",
        name: "env-var-drift",
        description: "Flags environment variables referenced in instruction files that are missing from .env.example.",
    },
    RuleMetadata {
        id: "RL007",
        name: "duplicate-rule-monorepo",
        description: "Flags substantive rules duplicated across multiple instruction files in the same repository.",
    },
];

pub struct LintContext {
    pub root: PathBuf,
    pub files: Vec<InstructionFile>,
    pub config: Config,
}

pub fn run_all_rules(ctx: &LintContext) -> Vec<Diagnostic> {
    let mut diagnostics = Vec::new();

    if !ctx.config.is_rule_ignored("RL001") {
        diagnostics.extend(rl001_paths::check(ctx));
    }
    if !ctx.config.is_rule_ignored("RL002") {
        diagnostics.extend(rl002_commands::check(ctx));
    }
    if !ctx.config.is_rule_ignored("RL003") {
        diagnostics.extend(rl003_budget::check(ctx));
    }
    if !ctx.config.is_rule_ignored("RL004") {
        diagnostics.extend(rl004_drift::check(ctx));
    }
    if !ctx.config.is_rule_ignored("RL005") {
        diagnostics.extend(rl005_skill::check(ctx));
    }
    if !ctx.config.is_rule_ignored("RL006") {
        diagnostics.extend(rl006_env::check(ctx));
    }
    if !ctx.config.is_rule_ignored("RL007") {
        diagnostics.extend(rl007_duplicate::check(ctx));
    }

    diagnostics.sort_by(|a, b| {
        a.file
            .cmp(&b.file)
            .then_with(|| a.line.cmp(&b.line))
            .then_with(|| a.rule_id.cmp(&b.rule_id))
    });

    diagnostics
}

/// Iterate lines of markdown content along with whether each line is inside a fenced code block.
pub fn iter_lines_with_fence_state(content: &str) -> Vec<(usize, &str, bool)> {
    let mut out = Vec::new();
    let mut in_fence = false;
    let mut fence_char = '`';

    for (idx, line) in content.lines().enumerate() {
        let trimmed = line.trim_start();
        if !in_fence {
            if trimmed.starts_with("```") {
                in_fence = true;
                fence_char = '`';
                out.push((idx + 1, line, true));
                continue;
            } else if trimmed.starts_with("~~~") {
                in_fence = true;
                fence_char = '~';
                out.push((idx + 1, line, true));
                continue;
            }
            out.push((idx + 1, line, false));
        } else {
            out.push((idx + 1, line, true));
            let close_prefix = if fence_char == '`' { "```" } else { "~~~" };
            if trimmed.starts_with(close_prefix) {
                in_fence = false;
            }
        }
    }

    out
}
