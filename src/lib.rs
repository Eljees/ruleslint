pub mod ai;
pub mod cli;
pub mod config;
pub mod discovery;
pub mod output;
pub mod rules;
pub mod tokens;

use std::fs;
use std::io::{self, Write};
use std::path::Path;
use std::time::Instant;

use clap::CommandFactory;
use thiserror::Error;

use crate::ai::{run_audit, AuditError};
use crate::cli::{
    AuditArgs, BudgetArgs, BudgetFormat, CheckArgs, Cli, Command, CompletionShell, InitArgs,
    OutputFormat,
};
use crate::config::{Config, ConfigError, CONFIG_FILE_NAME};
use crate::discovery::discover_files;
use crate::output::{
    build_budget_report, format_budget_json, format_budget_text, format_check_json,
    format_check_sarif, format_check_text, CheckReport,
};
use crate::rules::{run_all_rules, LintContext, Severity};
use crate::tokens::percent_of_context;

#[derive(Debug, Error)]
pub enum AppError {
    #[error("path does not exist: {0}")]
    PathNotFound(String),
    #[error("{0}")]
    Config(#[from] ConfigError),
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("{0}")]
    Audit(#[from] AuditError),
    #[error("{0}")]
    InitExists(String),
}

pub fn run(cli: Cli) -> Result<i32, AppError> {
    match cli.command {
        Command::Check(args) => run_check(args),
        Command::Budget(args) => run_budget(args),
        Command::Audit(args) => run_audit_cmd(args),
        Command::Init(args) => run_init(args),
        Command::Completions { shell } => run_completions(shell),
    }
}

fn run_completions(shell: CompletionShell) -> Result<i32, AppError> {
    let mut command = Cli::command();
    let name = command.get_name().to_owned();
    let mut script = Vec::new();
    clap_complete::generate(
        clap_complete::Shell::from(shell),
        &mut command,
        name,
        &mut script,
    );
    io::stdout().lock().write_all(&script)?;
    Ok(0)
}

fn resolve_root(path: &Path) -> Result<std::path::PathBuf, AppError> {
    if !path.exists() {
        return Err(AppError::PathNotFound(path.display().to_string()));
    }
    Ok(path.canonicalize().unwrap_or_else(|_| path.to_path_buf()))
}

fn run_check(args: CheckArgs) -> Result<i32, AppError> {
    let start = Instant::now();
    let root = resolve_root(&args.path)?;
    let mut cfg = Config::load(&root, args.config.as_deref())?;

    if let Some(max_total) = args.max_tokens {
        cfg.max_total_tokens = max_total;
    }
    if let Some(max_file) = args.max_file_tokens {
        cfg.max_file_tokens = max_file;
    }
    if args.strict {
        cfg.strict = true;
    }
    for rule_id in args.ignore {
        let upper = rule_id.to_uppercase();
        if !cfg.ignore.contains(&upper) {
            cfg.ignore.push(upper);
        }
    }

    let files = discover_files(&root, &cfg)?;
    let total_tokens: usize = files.iter().map(|f| f.tokens).sum();
    let files_checked = files.len();
    let context_window = cfg.context_window;
    let strict = cfg.strict;

    let ctx = LintContext {
        root: root.clone(),
        files,
        config: cfg,
    };

    let diagnostics = run_all_rules(&ctx);
    let errors = diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .count();
    let warnings = diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Warning)
        .count();

    let report = CheckReport {
        version: env!("CARGO_PKG_VERSION").to_string(),
        root: root.display().to_string(),
        elapsed_ms: start.elapsed().as_millis(),
        files_checked,
        total_tokens,
        context_window,
        context_percent: (percent_of_context(total_tokens, context_window) * 100.0).round() / 100.0,
        errors,
        warnings,
        diagnostics,
    };

    let rendered = match args.format {
        OutputFormat::Text => format_check_text(&report),
        OutputFormat::Json => format_check_json(&report),
        OutputFormat::Sarif => format_check_sarif(&report),
    };
    print!("{rendered}");

    if errors > 0 || (strict && warnings > 0) {
        Ok(1)
    } else {
        Ok(0)
    }
}

fn run_budget(args: BudgetArgs) -> Result<i32, AppError> {
    let root = resolve_root(&args.path)?;
    let cfg = Config::load(&root, args.config.as_deref())?;
    let files = discover_files(&root, &cfg)?;
    let report = build_budget_report(&root.display().to_string(), &files, cfg.context_window);

    let rendered = match args.format {
        BudgetFormat::Text => format_budget_text(&report),
        BudgetFormat::Json => format_budget_json(&report),
    };
    print!("{rendered}");
    Ok(0)
}

fn run_audit_cmd(args: AuditArgs) -> Result<i32, AppError> {
    let root = resolve_root(&args.path)?;
    let cfg = Config::load(&root, args.config.as_deref())?;
    let files = discover_files(&root, &cfg)?;

    let analysis = run_audit(&files, args.provider, args.model.as_deref())?;
    println!("{analysis}");
    Ok(0)
}

fn run_init(args: InitArgs) -> Result<i32, AppError> {
    let root = resolve_root(&args.path)?;
    let target = root.join(CONFIG_FILE_NAME);
    if target.exists() && !args.force {
        return Err(AppError::InitExists(format!(
            "{} already exists (pass --force to overwrite)",
            target.display()
        )));
    }
    fs::write(&target, Config::default_toml())?;
    println!("Created {}", target.display());
    Ok(0)
}
