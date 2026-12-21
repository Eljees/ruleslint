use std::collections::HashSet;
use std::fs;
use std::path::Path;
use std::sync::OnceLock;

use regex::Regex;

use crate::rules::{Diagnostic, LintContext, Severity};

const YARN_BUILTINS: &[&str] = &[
    "add",
    "audit",
    "autoclean",
    "bin",
    "cache",
    "check",
    "config",
    "create",
    "dedupe",
    "dlx",
    "exec",
    "explain",
    "generate-lock-entry",
    "global",
    "help",
    "import",
    "info",
    "init",
    "install",
    "licenses",
    "link",
    "list",
    "login",
    "logout",
    "node",
    "npm",
    "outdated",
    "owner",
    "pack",
    "patch",
    "patch-commit",
    "plugin",
    "policies",
    "publish",
    "rebuild",
    "remove",
    "run",
    "search",
    "set",
    "stage",
    "tag",
    "team",
    "unlink",
    "unplug",
    "up",
    "upgrade",
    "upgrade-interactive",
    "version",
    "versions",
    "why",
    "workspace",
    "workspaces",
];

fn npm_run_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"\b(?:npm|pnpm|yarn)\s+run\s+([a-zA-Z0-9_:.-]+)").expect("valid npm run regex")
    })
}

fn yarn_direct_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"\byarn\s+([a-zA-Z0-9_:.-]+)").expect("valid yarn regex"))
}

fn make_target_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"\bmake\s+([a-zA-Z0-9_.-]+)").expect("valid make regex"))
}

fn cargo_bin_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"\bcargo\s+run\b[^\n`|;&]*--bin(?:=|\s+)([a-zA-Z0-9_-]+)")
            .expect("valid cargo bin regex")
    })
}

fn makefile_target_def_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"^([a-zA-Z0-9_.-]+)\s*:(?:[^=]|$)").expect("valid makefile regex")
    })
}

pub fn check(ctx: &LintContext) -> Vec<Diagnostic> {
    let npm_scripts = parse_package_json_scripts(&ctx.root);
    let make_targets = parse_makefile_targets(&ctx.root);
    let cargo_bins = parse_cargo_bins(&ctx.root);

    if npm_scripts.is_none() && make_targets.is_none() && cargo_bins.is_none() {
        return Vec::new();
    }

    let mut diagnostics = Vec::new();

    for file in &ctx.files {
        for (idx, line) in file.content.lines().enumerate() {
            let line_no = idx + 1;

            if let Some(scripts) = &npm_scripts {
                let mut checked_on_line = HashSet::new();

                for cap in npm_run_re().captures_iter(line) {
                    let script = &cap[1];
                    if is_placeholder(script) || !checked_on_line.insert(script.to_string()) {
                        continue;
                    }
                    if !scripts.contains(script) {
                        diagnostics.push(Diagnostic {
                            rule_id: "RL002".to_string(),
                            rule_name: "dead-command-reference".to_string(),
                            severity: Severity::Error,
                            file: file.rel_path.clone(),
                            line: Some(line_no),
                            message: format!(
                                "Script `{script}` is referenced but not defined in package.json"
                            ),
                            suggestion: Some(format!(
                                "Check `scripts` in package.json or update the command referencing `{script}`."
                            )),
                        });
                    }
                }

                for cap in yarn_direct_re().captures_iter(line) {
                    let script = &cap[1];
                    if script.starts_with('-')
                        || YARN_BUILTINS.contains(&script)
                        || is_placeholder(script)
                        || !checked_on_line.insert(script.to_string())
                    {
                        continue;
                    }
                    // Only flag yarn <script> if it looks like a script invocation (in backticks or shell context)
                    if !scripts.contains(script)
                        && looks_like_command_invocation(line, "yarn", script)
                    {
                        diagnostics.push(Diagnostic {
                            rule_id: "RL002".to_string(),
                            rule_name: "dead-command-reference".to_string(),
                            severity: Severity::Error,
                            file: file.rel_path.clone(),
                            line: Some(line_no),
                            message: format!(
                                "Yarn script `{script}` is referenced but not defined in package.json"
                            ),
                            suggestion: Some(format!(
                                "Add `{script}` to package.json scripts or update the instruction."
                            )),
                        });
                    }
                }
            }

            if let Some(targets) = &make_targets {
                let mut checked_targets = HashSet::new();
                for cap in make_target_re().captures_iter(line) {
                    let target = &cap[1];
                    if target.starts_with('-')
                        || is_placeholder(target)
                        || !looks_like_command_invocation(line, "make", target)
                        || !checked_targets.insert(target.to_string())
                    {
                        continue;
                    }
                    if !targets.contains(target) {
                        diagnostics.push(Diagnostic {
                            rule_id: "RL002".to_string(),
                            rule_name: "dead-command-reference".to_string(),
                            severity: Severity::Error,
                            file: file.rel_path.clone(),
                            line: Some(line_no),
                            message: format!(
                                "Makefile target `make {target}` does not exist in Makefile"
                            ),
                            suggestion: Some(format!(
                                "Verify target `{target}` in Makefile or update the instruction."
                            )),
                        });
                    }
                }
            }

            if let Some(bins) = &cargo_bins {
                let mut checked_bins = HashSet::new();
                for cap in cargo_bin_re().captures_iter(line) {
                    let bin = &cap[1];
                    if is_placeholder(bin) || !checked_bins.insert(bin.to_string()) {
                        continue;
                    }
                    if !bins.contains(bin) {
                        diagnostics.push(Diagnostic {
                            rule_id: "RL002".to_string(),
                            rule_name: "dead-command-reference".to_string(),
                            severity: Severity::Error,
                            file: file.rel_path.clone(),
                            line: Some(line_no),
                            message: format!(
                                "Cargo binary `cargo run --bin {bin}` does not exist in Cargo.toml"
                            ),
                            suggestion: Some(format!(
                                "Check `[[bin]]` or `[package].name` in Cargo.toml for `{bin}`."
                            )),
                        });
                    }
                }
            }
        }
    }

    diagnostics
}

fn looks_like_command_invocation(line: &str, tool: &str, arg: &str) -> bool {
    let needle = format!("{tool} {arg}");
    let trimmed = line.trim_start();
    // Avoid matching English prose like "make sure" or "make changes" or "yarn is fast"
    if tool == "make" {
        const ENGLISH_WORDS: &[&str] = &[
            "sure",
            "changes",
            "it",
            "the",
            "a",
            "an",
            "this",
            "that",
            "use",
            "sense",
            "new",
            "all",
            "any",
            "your",
            "our",
            "them",
            "code",
            "files",
            "tests",
            "PRs",
            "commits",
            "requests",
            "calls",
            "decisions",
            "assumptions",
            "edits",
            "updates",
            "progress",
            "clear",
            "explicit",
            "minimal",
            "small",
            "atomic",
            "focused",
        ];
        if ENGLISH_WORDS.contains(&arg) {
            return false;
        }
    }
    trimmed.starts_with(&needle)
        || trimmed.starts_with(&format!("$ {needle}"))
        || line.contains(&format!("`{needle}"))
}

fn is_placeholder(token: &str) -> bool {
    let lower = token.to_ascii_lowercase();
    lower.contains("example")
        || lower == "script"
        || lower == "target"
        || lower == "name"
        || lower == "bin"
        || lower == "foo"
        || lower == "bar"
        || token.starts_with('<')
        || token.starts_with('$')
}

fn parse_package_json_scripts(root: &Path) -> Option<HashSet<String>> {
    let path = root.join("package.json");
    let raw = fs::read_to_string(path).ok()?;
    let val: serde_json::Value = serde_json::from_str(&raw).ok()?;
    let mut set = HashSet::new();
    if let Some(obj) = val.get("scripts").and_then(|s| s.as_object()) {
        for k in obj.keys() {
            set.insert(k.clone());
        }
    }
    Some(set)
}

fn parse_makefile_targets(root: &Path) -> Option<HashSet<String>> {
    let candidates = ["Makefile", "makefile", "GNUmakefile"];
    let path = candidates
        .iter()
        .map(|c| root.join(c))
        .find(|p| p.exists())?;
    let raw = fs::read_to_string(path).ok()?;
    let mut set = HashSet::new();
    for line in raw.lines() {
        if let Some(cap) = makefile_target_def_re().captures(line) {
            let target = &cap[1];
            if !target.starts_with('.') {
                set.insert(target.to_string());
            }
        }
    }
    Some(set)
}

fn parse_cargo_bins(root: &Path) -> Option<HashSet<String>> {
    let path = root.join("Cargo.toml");
    let raw = fs::read_to_string(&path).ok()?;
    let val: toml::Value = toml::from_str(&raw).ok()?;
    let mut set = HashSet::new();

    collect_cargo_manifest_bins(root, &val, &mut set);

    // Also scan workspace members if present
    if let Some(members) = val
        .get("workspace")
        .and_then(|w| w.get("members"))
        .and_then(|m| m.as_array())
    {
        for m in members {
            if let Some(member_str) = m.as_str() {
                let member_dir = root.join(member_str);
                let member_toml = member_dir.join("Cargo.toml");
                if let Ok(m_raw) = fs::read_to_string(&member_toml) {
                    if let Ok(m_val) = toml::from_str::<toml::Value>(&m_raw) {
                        collect_cargo_manifest_bins(&member_dir, &m_val, &mut set);
                    }
                }
            }
        }
    }

    Some(set)
}

fn collect_cargo_manifest_bins(dir: &Path, val: &toml::Value, out: &mut HashSet<String>) {
    if let Some(name) = val
        .get("package")
        .and_then(|p| p.get("name"))
        .and_then(|n| n.as_str())
    {
        if dir.join("src/main.rs").exists() || val.get("bin").is_none() {
            out.insert(name.to_string());
        }
    }

    if let Some(bins) = val.get("bin").and_then(|b| b.as_array()) {
        for bin in bins {
            if let Some(name) = bin.get("name").and_then(|n| n.as_str()) {
                out.insert(name.to_string());
            }
        }
    }

    // Auto-discovered src/bin/*.rs
    let bin_dir = dir.join("src/bin");
    if let Ok(entries) = fs::read_dir(bin_dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.extension().and_then(|e| e.to_str()) == Some("rs") {
                if let Some(stem) = p.file_stem().and_then(|s| s.to_str()) {
                    out.insert(stem.to_string());
                }
            } else if p.is_dir() && p.join("main.rs").exists() {
                if let Some(name) = p.file_name().and_then(|s| s.to_str()) {
                    out.insert(name.to_string());
                }
            }
        }
    }
}
