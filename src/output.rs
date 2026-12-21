use std::collections::BTreeMap;

use colored::Colorize;
use serde::Serialize;
use serde_json::json;

use crate::discovery::InstructionFile;
use crate::rules::{Diagnostic, Severity, ALL_RULES};
use crate::tokens::percent_of_context;

#[derive(Debug, Serialize)]
pub struct CheckReport {
    pub version: String,
    pub root: String,
    pub elapsed_ms: u128,
    pub files_checked: usize,
    pub total_tokens: usize,
    pub context_window: usize,
    pub context_percent: f64,
    pub errors: usize,
    pub warnings: usize,
    pub diagnostics: Vec<Diagnostic>,
}

#[derive(Debug, Serialize)]
pub struct BudgetEntry {
    pub file: String,
    pub kind: String,
    pub bytes: usize,
    pub tokens: usize,
    pub context_percent: f64,
}

#[derive(Debug, Serialize)]
pub struct BudgetReport {
    pub version: String,
    pub root: String,
    pub context_window: usize,
    pub total_bytes: usize,
    pub total_tokens: usize,
    pub total_context_percent: f64,
    pub files: Vec<BudgetEntry>,
}

pub fn format_check_text(report: &CheckReport) -> String {
    let mut out = String::new();

    if report.files_checked == 0 {
        out.push_str(&format!(
            "{}\n",
            "No agent instruction files found.".yellow()
        ));
        return out;
    }

    let mut by_file: BTreeMap<&str, Vec<&Diagnostic>> = BTreeMap::new();
    for d in &report.diagnostics {
        by_file.entry(d.file.as_str()).or_default().push(d);
    }

    for (file, diags) in by_file {
        out.push_str(&format!("{}\n", file.bold().underline()));
        for d in diags {
            let loc = d
                .line
                .map(|l| format!("L{l}"))
                .unwrap_or_else(|| "file".to_string());
            let sev = match d.severity {
                Severity::Error => "error".red().bold(),
                Severity::Warning => "warning".yellow().bold(),
                Severity::Info => "info".cyan().bold(),
            };
            out.push_str(&format!(
                "  {loc:<6} {sev:<8} {}  {}\n",
                d.rule_id.dimmed(),
                d.message
            ));
            if let Some(s) = &d.suggestion {
                out.push_str(&format!("         {} {}\n", "hint:".dimmed(), s.dimmed()));
            }
        }
        out.push('\n');
    }

    let summary_status = if report.errors > 0 {
        format!("{} error(s), {} warning(s)", report.errors, report.warnings)
            .red()
            .bold()
    } else if report.warnings > 0 {
        format!("0 errors, {} warning(s)", report.warnings)
            .yellow()
            .bold()
    } else {
        "0 errors, 0 warnings".green().bold()
    };

    out.push_str(&format!(
        "Checked {} file(s) (~{} tokens, {:.2}% of {}k context) in {}ms — {}\n",
        report.files_checked,
        report.total_tokens,
        report.context_percent,
        report.context_window / 1000,
        report.elapsed_ms,
        summary_status
    ));

    out
}

pub fn format_check_json(report: &CheckReport) -> String {
    serde_json::to_string_pretty(report).unwrap_or_else(|_| "{}".to_string())
}

pub fn format_check_sarif(report: &CheckReport) -> String {
    let rules: Vec<_> = ALL_RULES
        .iter()
        .map(|r| {
            json!({
                "id": r.id,
                "name": r.name,
                "shortDescription": { "text": r.description }
            })
        })
        .collect();

    let results: Vec<_> = report
        .diagnostics
        .iter()
        .map(|d| {
            let region = d
                .line
                .map(|l| json!({ "startLine": l }))
                .unwrap_or_else(|| json!({ "startLine": 1 }));
            json!({
                "ruleId": d.rule_id,
                "level": d.severity.sarif_level(),
                "message": { "text": d.message },
                "locations": [
                    {
                        "physicalLocation": {
                            "artifactLocation": { "uri": d.file },
                            "region": region
                        }
                    }
                ]
            })
        })
        .collect();

    let sarif = json!({
        "$schema": "https://raw.githubusercontent.com/oasis-tcs/sarif-spec/main/sarif-2.1/schema/sarif-schema-2.1.0.json",
        "version": "2.1.0",
        "runs": [
            {
                "tool": {
                    "driver": {
                        "name": "ruleslint",
                        "version": report.version,
                        "informationUri": "https://github.com/namnhcntt/ruleslint",
                        "rules": rules
                    }
                },
                "results": results
            }
        ]
    });

    serde_json::to_string_pretty(&sarif).unwrap_or_else(|_| "{}".to_string())
}

pub fn build_budget_report(
    root: &str,
    files: &[InstructionFile],
    context_window: usize,
) -> BudgetReport {
    let mut entries = Vec::with_capacity(files.len());
    let mut total_bytes = 0usize;
    let mut total_tokens = 0usize;

    for f in files {
        total_bytes += f.bytes;
        total_tokens += f.tokens;
        entries.push(BudgetEntry {
            file: f.rel_path.clone(),
            kind: f.kind.as_str().to_string(),
            bytes: f.bytes,
            tokens: f.tokens,
            context_percent: round2(percent_of_context(f.tokens, context_window)),
        });
    }

    BudgetReport {
        version: env!("CARGO_PKG_VERSION").to_string(),
        root: root.to_string(),
        context_window,
        total_bytes,
        total_tokens,
        total_context_percent: round2(percent_of_context(total_tokens, context_window)),
        files: entries,
    }
}

pub fn format_budget_text(report: &BudgetReport) -> String {
    if report.files.is_empty() {
        return format!("{}\n", "No agent instruction files found.".yellow());
    }

    let total_label = format!("TOTAL ({} files)", report.files.len());
    let file_col = report
        .files
        .iter()
        .map(|f| f.file.len())
        .max()
        .unwrap_or(10)
        .max(total_label.len())
        .max(10);
    let kind_col = 11usize;
    let ctx_label = format!("% {}K", report.context_window / 1000);

    let mut out = String::new();
    out.push_str(&format!(
        "{}  {}  {}  {}  {}  {}\n",
        format!("{:<file_col$}", "FILE").bold(),
        format!("{:<kind_col$}", "KIND").bold(),
        format!("{:>8}", "SIZE").bold(),
        format!("{:>8}", "TOKENS").bold(),
        format!("{:>7}", ctx_label).bold(),
        "BAR".bold(),
    ));
    out.push_str(&format!(
        "{}\n",
        "-".repeat(file_col + kind_col + 44).dimmed()
    ));

    let max_tokens = report
        .files
        .iter()
        .map(|f| f.tokens)
        .max()
        .unwrap_or(1)
        .max(1);

    for f in &report.files {
        let bar = render_bar(f.tokens, max_tokens, 16);
        out.push_str(&format!(
            "{:<file_col$}  {:<kind_col$}  {:>8}  {:>8}  {:>6.2}%  {}\n",
            f.file,
            f.kind,
            format_bytes(f.bytes),
            f.tokens,
            f.context_percent,
            bar,
            file_col = file_col,
            kind_col = kind_col
        ));
    }

    out.push_str(&format!(
        "{}\n",
        "-".repeat(file_col + kind_col + 44).dimmed()
    ));

    let total_bar = render_bar(report.total_tokens, report.context_window, 16);
    out.push_str(&format!(
        "{}  {:<kind_col$}  {}  {}  {:>6.2}%  {}\n",
        format!("{:<file_col$}", total_label).bold(),
        "",
        format!("{:>8}", format_bytes(report.total_bytes)).bold(),
        format!("{:>8}", report.total_tokens).bold(),
        report.total_context_percent,
        total_bar,
        kind_col = kind_col
    ));

    out
}

pub fn format_budget_json(report: &BudgetReport) -> String {
    serde_json::to_string_pretty(report).unwrap_or_else(|_| "{}".to_string())
}

fn render_bar(value: usize, max: usize, width: usize) -> String {
    if max == 0 {
        return format!("[{}]", "░".repeat(width));
    }
    let ratio = (value as f64 / max as f64).clamp(0.0, 1.0);
    let filled = ((ratio * width as f64).round() as usize).min(width);
    let empty = width.saturating_sub(filled);
    format!("[{}{}]", "█".repeat(filled), "░".repeat(empty))
}

fn format_bytes(bytes: usize) -> String {
    if bytes < 1024 {
        format!("{bytes} B")
    } else {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    }
}

fn round2(val: f64) -> f64 {
    (val * 100.0).round() / 100.0
}
