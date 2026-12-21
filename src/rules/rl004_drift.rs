use std::collections::BTreeMap;
use std::sync::OnceLock;

use regex::Regex;

use crate::discovery::InstructionFile;
use crate::rules::{iter_lines_with_fence_state, Diagnostic, LintContext, Severity};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum PackageManager {
    Pnpm,
    Npm,
    Yarn,
    Bun,
}

impl PackageManager {
    fn as_str(&self) -> &'static str {
        match self {
            Self::Pnpm => "pnpm",
            Self::Npm => "npm",
            Self::Yarn => "yarn",
            Self::Bun => "bun",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum TestRunner {
    Vitest,
    Jest,
    Mocha,
}

impl TestRunner {
    fn as_str(&self) -> &'static str {
        match self {
            Self::Vitest => "vitest",
            Self::Jest => "jest",
            Self::Mocha => "mocha",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Indentation {
    Tabs,
    Spaces,
}

impl Indentation {
    fn as_str(&self) -> &'static str {
        match self {
            Self::Tabs => "tabs",
            Self::Spaces => "spaces",
        }
    }
}

fn pm_directive_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(
            r"(?i)\b(?:use|prefer|run|always use|install with)\s+`?(pnpm|npm|yarn|bun)`?\b|\b(pnpm|npm|yarn|bun)\s+(?:install|run|test|add)\b",
        )
        .expect("valid pm regex")
    })
}

fn test_runner_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(
            r"(?i)\b(?:use|prefer|run|tests?\s+(?:use|with|via))\s+`?(vitest|jest|mocha)`?\b",
        )
        .expect("valid test runner regex")
    })
}

fn tabs_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?i)\b(?:use|prefer|indent(?:ation)?\s+(?:with|using))\s+tabs?\b|\btab\s+indentation\b")
            .expect("valid tabs regex")
    })
}

fn spaces_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(
            r"(?i)\b(?:use|prefer|indent(?:ation)?\s+(?:with|using))\s+(?:2|4)?\s*spaces?\b|\b(?:2|4)-space\s+indent",
        )
        .expect("valid spaces regex")
    })
}

pub fn check(ctx: &LintContext) -> Vec<Diagnostic> {
    let agent_docs: Vec<&InstructionFile> = ctx
        .files
        .iter()
        .filter(|f| f.kind.is_top_level_agent_doc())
        .collect();

    if agent_docs.len() < 2 {
        return Vec::new();
    }

    let mut diagnostics = Vec::new();

    // 1. Package manager contradiction
    let mut pm_by_file: BTreeMap<&str, PackageManager> = BTreeMap::new();
    for doc in &agent_docs {
        if let Some(pm) = detect_package_manager(&doc.content) {
            pm_by_file.insert(doc.rel_path.as_str(), pm);
        }
    }
    report_contradictions(
        &pm_by_file,
        "package manager",
        |v| v.as_str(),
        &mut diagnostics,
    );

    // 2. Test runner contradiction
    let mut tr_by_file: BTreeMap<&str, TestRunner> = BTreeMap::new();
    for doc in &agent_docs {
        if let Some(tr) = detect_test_runner(&doc.content) {
            tr_by_file.insert(doc.rel_path.as_str(), tr);
        }
    }
    report_contradictions(&tr_by_file, "test runner", |v| v.as_str(), &mut diagnostics);

    // 3. Indentation contradiction
    let mut indent_by_file: BTreeMap<&str, Indentation> = BTreeMap::new();
    for doc in &agent_docs {
        if let Some(ind) = detect_indentation(&doc.content) {
            indent_by_file.insert(doc.rel_path.as_str(), ind);
        }
    }
    report_contradictions(
        &indent_by_file,
        "indentation style",
        |v| v.as_str(),
        &mut diagnostics,
    );

    // 4. Major size/staleness divergence between root-level agent docs
    let root_docs: Vec<&InstructionFile> = agent_docs
        .iter()
        .copied()
        .filter(|d| !d.rel_path.contains('/') || d.rel_path.starts_with(".github/"))
        .collect();

    if root_docs.len() >= 2 {
        if let (Some(largest), Some(smallest)) = (
            root_docs.iter().max_by_key(|d| d.tokens),
            root_docs.iter().min_by_key(|d| d.tokens),
        ) {
            if largest.tokens >= 500
                && smallest.tokens > 0
                && largest.tokens >= smallest.tokens * 5
                && !is_pointer_doc(&smallest.content)
            {
                diagnostics.push(Diagnostic {
                    rule_id: "RL004".to_string(),
                    rule_name: "cross-agent-drift".to_string(),
                    severity: Severity::Warning,
                    file: smallest.rel_path.clone(),
                    line: None,
                    message: format!(
                        "Major size divergence: `{}` (~{} tokens) vs `{}` (~{} tokens) — instructions may have drifted out of sync",
                        smallest.rel_path, smallest.tokens, largest.rel_path, largest.tokens
                    ),
                    suggestion: Some(format!(
                        "Sync shared rules or turn `{}` into an explicit pointer to `{}`.",
                        smallest.rel_path, largest.rel_path
                    )),
                });
            }
        }
    }

    diagnostics
}

fn report_contradictions<T: Copy + Eq + Ord>(
    by_file: &BTreeMap<&str, T>,
    topic: &str,
    label: impl Fn(T) -> &'static str,
    out: &mut Vec<Diagnostic>,
) {
    let mut groups: BTreeMap<T, Vec<&str>> = BTreeMap::new();
    for (file, val) in by_file {
        groups.entry(*val).or_default().push(*file);
    }

    if groups.len() <= 1 {
        return;
    }

    let summary = groups
        .iter()
        .map(|(val, files)| format!("{} ({})", label(*val), files.join(", ")))
        .collect::<Vec<_>>()
        .join(" vs ");

    let first_file = by_file.keys().next().copied().unwrap_or("<repo>");
    out.push(Diagnostic {
        rule_id: "RL004".to_string(),
        rule_name: "cross-agent-drift".to_string(),
        severity: Severity::Error,
        file: first_file.to_string(),
        line: None,
        message: format!("Conflicting {topic} directives across agent files: {summary}"),
        suggestion: Some(format!(
            "Standardize the {topic} directive across all agent instruction files."
        )),
    });
}

fn detect_package_manager(content: &str) -> Option<PackageManager> {
    let mut found = Vec::new();
    for (_, line, in_fence) in iter_lines_with_fence_state(content) {
        if in_fence {
            continue;
        }
        let lower = line.to_ascii_lowercase();
        if lower.contains("do not use")
            || lower.contains("don't use")
            || lower.contains("never use")
        {
            continue;
        }
        for cap in pm_directive_re().captures_iter(line) {
            let m = cap.get(1).or_else(|| cap.get(2)).map(|m| m.as_str());
            let pm = match m.map(|s| s.to_ascii_lowercase()).as_deref() {
                Some("pnpm") => Some(PackageManager::Pnpm),
                Some("npm") => Some(PackageManager::Npm),
                Some("yarn") => Some(PackageManager::Yarn),
                Some("bun") => Some(PackageManager::Bun),
                _ => None,
            };
            if let Some(p) = pm {
                if !found.contains(&p) {
                    found.push(p);
                }
            }
        }
    }
    if found.len() == 1 {
        Some(found[0])
    } else {
        None
    }
}

fn detect_test_runner(content: &str) -> Option<TestRunner> {
    let mut found = Vec::new();
    for (_, line, in_fence) in iter_lines_with_fence_state(content) {
        if in_fence {
            continue;
        }
        let lower = line.to_ascii_lowercase();
        if lower.contains("do not use")
            || lower.contains("don't use")
            || lower.contains("never use")
        {
            continue;
        }
        for cap in test_runner_re().captures_iter(line) {
            let tr = match cap[1].to_ascii_lowercase().as_str() {
                "vitest" => Some(TestRunner::Vitest),
                "jest" => Some(TestRunner::Jest),
                "mocha" => Some(TestRunner::Mocha),
                _ => None,
            };
            if let Some(t) = tr {
                if !found.contains(&t) {
                    found.push(t);
                }
            }
        }
    }
    if found.len() == 1 {
        Some(found[0])
    } else {
        None
    }
}

fn detect_indentation(content: &str) -> Option<Indentation> {
    let mut has_tabs = false;
    let mut has_spaces = false;

    for (_, line, in_fence) in iter_lines_with_fence_state(content) {
        if in_fence {
            continue;
        }
        let lower = line.to_ascii_lowercase();
        if lower.contains("do not use")
            || lower.contains("don't use")
            || lower.contains("never use")
        {
            continue;
        }
        if tabs_re().is_match(line) {
            has_tabs = true;
        }
        if spaces_re().is_match(line) {
            has_spaces = true;
        }
    }

    match (has_tabs, has_spaces) {
        (true, false) => Some(Indentation::Tabs),
        (false, true) => Some(Indentation::Spaces),
        _ => None,
    }
}

fn is_pointer_doc(content: &str) -> bool {
    let lower = content.to_ascii_lowercase();
    (lower.contains("see `agents.md`")
        || lower.contains("see agents.md")
        || lower.contains("see `claude.md`")
        || lower.contains("see claude.md")
        || lower.contains("@agents.md")
        || lower.contains("@claude.md")
        || lower.contains("follow agents.md")
        || lower.contains("follow claude.md"))
        && content.lines().count() <= 20
}
