use std::collections::HashSet;
use std::fs;
use std::path::Path;
use std::sync::OnceLock;

use regex::Regex;

use crate::rules::{Diagnostic, LintContext, Severity};

const IGNORED_SYSTEM_VARS: &[&str] = &[
    "PATH",
    "HOME",
    "USER",
    "PWD",
    "SHELL",
    "CI",
    "NODE_ENV",
    "RUST_LOG",
    "RUST_BACKTRACE",
    "ANTHROPIC_API_KEY",
    "OPENAI_API_KEY",
    "GH_TOKEN",
    "GITHUB_TOKEN",
    "TERM",
    "LANG",
    "LC_ALL",
    "EDITOR",
    "VISUAL",
    "TMPDIR",
    "TEMP",
    "TMP",
    "XDG_CONFIG_HOME",
    "XDG_DATA_HOME",
    "XDG_CACHE_HOME",
    "CARGO_HOME",
    "RUSTUP_HOME",
    "GOPATH",
    "GOROOT",
    "VIRTUAL_ENV",
    "PYTHONPATH",
    "DEBUG",
    "VERBOSE",
    "NO_COLOR",
    "FORCE_COLOR",
    "TZ",
    "HOSTNAME",
    "GITHUB_ACTIONS",
    "GITHUB_WORKSPACE",
    "GITHUB_SHA",
    "GITHUB_REF",
    "GITHUB_REPOSITORY",
    "GITHUB_ACTOR",
    "GITHUB_ENV",
    "GITHUB_OUTPUT",
    "GITHUB_STEP_SUMMARY",
    "RUNNER_OS",
    "RUNNER_TEMP",
    "VAR_NAME",
    "MY_VAR",
    "YOUR_API_KEY",
    "EXAMPLE_VAR",
];

fn env_def_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"^\s*#?\s*(?:export\s+)?([A-Z][A-Z0-9_]{1,})\s*=").expect("valid env def regex")
    })
}

fn env_ref_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(
            r#"(?:\$\{([A-Z][A-Z0-9_]{2,})\}|\$([A-Z][A-Z0-9_]{2,})\b|process\.env\.([A-Z][A-Z0-9_]{2,})\b|os\.environ\[["']([A-Z][A-Z0-9_]{2,})["']\]|os\.getenv\(["']([A-Z][A-Z0-9_]{2,})["']\)|env::var\(["']([A-Z][A-Z0-9_]{2,})["']\))"#,
        )
        .expect("valid env ref regex")
    })
}

pub fn check(ctx: &LintContext) -> Vec<Diagnostic> {
    let Some(defined_vars) = parse_env_example(&ctx.root) else {
        return Vec::new();
    };

    let mut diagnostics = Vec::new();

    for file in &ctx.files {
        let mut reported_in_file = HashSet::new();

        for (idx, line) in file.content.lines().enumerate() {
            let line_no = idx + 1;

            for cap in env_ref_re().captures_iter(line) {
                let var_name = (1..=6).find_map(|i| cap.get(i).map(|m| m.as_str()));
                let Some(var) = var_name else {
                    continue;
                };

                if IGNORED_SYSTEM_VARS.contains(&var)
                    || defined_vars.contains(var)
                    || !reported_in_file.insert(var.to_string())
                {
                    continue;
                }

                diagnostics.push(Diagnostic {
                    rule_id: "RL006".to_string(),
                    rule_name: "env-var-drift".to_string(),
                    severity: Severity::Warning,
                    file: file.rel_path.clone(),
                    line: Some(line_no),
                    message: format!(
                        "Environment variable `{var}` is referenced but missing from .env.example"
                    ),
                    suggestion: Some(format!(
                        "Document `{var}=` in .env.example or remove the stale reference."
                    )),
                });
            }
        }
    }

    diagnostics
}

fn parse_env_example(root: &Path) -> Option<HashSet<String>> {
    let path = root.join(".env.example");
    let raw = fs::read_to_string(path).ok()?;
    let mut vars = HashSet::new();
    for line in raw.lines() {
        if let Some(cap) = env_def_re().captures(line) {
            vars.insert(cap[1].to_string());
        }
    }
    Some(vars)
}
