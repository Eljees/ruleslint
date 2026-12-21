use crate::rules::{Diagnostic, LintContext, Severity};
use crate::tokens::percent_of_context;

pub fn check(ctx: &LintContext) -> Vec<Diagnostic> {
    let mut diagnostics = Vec::new();
    let max_file = ctx.config.max_file_tokens;
    let max_total = ctx.config.max_total_tokens;
    let window = ctx.config.context_window;

    let mut total_tokens = 0usize;

    for file in &ctx.files {
        total_tokens += file.tokens;
        if file.tokens > max_file {
            let pct = percent_of_context(file.tokens, window);
            let severity = if file.tokens > max_file.saturating_mul(2) {
                Severity::Error
            } else {
                Severity::Warning
            };
            diagnostics.push(Diagnostic {
                rule_id: "RL003".to_string(),
                rule_name: "token-budget-bloat".to_string(),
                severity,
                file: file.rel_path.clone(),
                line: None,
                message: format!(
                    "File uses ~{} tokens ({pct:.2}% of {}k context), exceeding --max-file-tokens ({})",
                    file.tokens,
                    window / 1000,
                    max_file
                ),
                suggestion: Some(
                    "Trim redundant examples or split specialized guidance into on-demand docs/skills."
                        .to_string(),
                ),
            });
        }
    }

    if total_tokens > max_total {
        let pct = percent_of_context(total_tokens, window);
        let severity = if total_tokens > max_total.saturating_mul(2) {
            Severity::Error
        } else {
            Severity::Warning
        };
        diagnostics.push(Diagnostic {
            rule_id: "RL003".to_string(),
            rule_name: "token-budget-bloat".to_string(),
            severity,
            file: "<repo>".to_string(),
            line: None,
            message: format!(
                "Total instruction load is ~{total_tokens} tokens ({pct:.2}% of {}k context), exceeding --max-tokens ({max_total})",
                window / 1000
            ),
            suggestion: Some(
                "Deduplicate shared rules across agent files or move long references out of always-loaded files."
                    .to_string(),
            ),
        });
    }

    diagnostics
}
