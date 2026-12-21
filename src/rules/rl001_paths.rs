use std::collections::HashSet;
use std::path::Path;
use std::sync::OnceLock;

use globset::Glob;
use regex::Regex;

use crate::discovery::collect_repo_paths;
use crate::rules::{iter_lines_with_fence_state, Diagnostic, LintContext, Severity};

const KNOWN_EXTENSIONS: &[&str] = &[
    "rs",
    "ts",
    "tsx",
    "js",
    "jsx",
    "mjs",
    "cjs",
    "py",
    "go",
    "rb",
    "java",
    "kt",
    "swift",
    "c",
    "cc",
    "cpp",
    "h",
    "hpp",
    "cs",
    "php",
    "sh",
    "bash",
    "zsh",
    "md",
    "mdx",
    "mdc",
    "json",
    "yaml",
    "yml",
    "toml",
    "xml",
    "html",
    "css",
    "scss",
    "sass",
    "less",
    "sql",
    "graphql",
    "gql",
    "proto",
    "env",
    "txt",
    "lock",
    "cfg",
    "ini",
    "conf",
    "tf",
    "nix",
    "vue",
    "svelte",
    "astro",
    "dart",
    "ex",
    "exs",
    "erl",
    "zig",
    "lua",
    "r",
    "pl",
    "pm",
    "gradle",
    "cmake",
    "mk",
    "dockerfile",
    "example",
    "sample",
    "template",
];

const MIME_PREFIXES: &[&str] = &[
    "application/",
    "text/",
    "image/",
    "audio/",
    "video/",
    "multipart/",
    "font/",
];

const PLACEHOLDER_SEGMENTS: &[&str] = &[
    "path/to/", "your-", "my-", "example/", "foo/", "bar/", "baz/", "...", "<", ">",
];

fn md_link_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"\[[^\]]*\]\(([^)\s]+)\)").expect("valid md link regex"))
}

fn backtick_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"`([^`\n]+)`").expect("valid backtick regex"))
}

pub fn check(ctx: &LintContext) -> Vec<Diagnostic> {
    let mut diagnostics = Vec::new();
    let mut cached_repo_paths: Option<Vec<String>> = None;

    for file in &ctx.files {
        let file_dir = file.path.parent().unwrap_or(&ctx.root);
        let mut seen_on_line = HashSet::new();

        for (line_no, line, in_fence) in iter_lines_with_fence_state(&file.content) {
            if in_fence {
                continue;
            }
            seen_on_line.clear();

            // 1. Check local markdown links: [text](target)
            for cap in md_link_re().captures_iter(line) {
                let raw_target = cap[1].trim();
                if let Some(clean) = normalize_markdown_link(raw_target) {
                    if !seen_on_line.insert(clean.clone()) {
                        continue;
                    }
                    if !path_exists(&ctx.root, file_dir, &clean, &mut cached_repo_paths) {
                        diagnostics.push(Diagnostic {
                            rule_id: "RL001".to_string(),
                            rule_name: "broken-path-reference".to_string(),
                            severity: Severity::Error,
                            file: file.rel_path.clone(),
                            line: Some(line_no),
                            message: format!("Broken markdown link target `{clean}` does not exist in repository"),
                            suggestion: Some(format!("Update or remove the broken link to `{clean}`.")),
                        });
                    }
                }
            }

            // 2. Check inline backticked paths
            for cap in backtick_re().captures_iter(line) {
                let token = cap[1].trim();
                if let Some(clean) = normalize_backtick_path(token) {
                    if !seen_on_line.insert(clean.clone()) {
                        continue;
                    }
                    if !path_exists(&ctx.root, file_dir, &clean, &mut cached_repo_paths) {
                        diagnostics.push(Diagnostic {
                            rule_id: "RL001".to_string(),
                            rule_name: "broken-path-reference".to_string(),
                            severity: Severity::Error,
                            file: file.rel_path.clone(),
                            line: Some(line_no),
                            message: format!(
                                "Referenced path `{clean}` does not exist in repository"
                            ),
                            suggestion: Some(format!(
                                "Verify the file path `{clean}` or remove the stale reference."
                            )),
                        });
                    }
                }
            }
        }
    }

    diagnostics
}

fn normalize_markdown_link(raw: &str) -> Option<String> {
    if raw.is_empty()
        || raw.starts_with('#')
        || raw.starts_with("http://")
        || raw.starts_with("https://")
        || raw.starts_with("mailto:")
        || raw.starts_with("tel:")
        || raw.starts_with("ftp://")
        || raw.starts_with("data:")
        || raw.starts_with("file://")
    {
        return None;
    }

    let stripped = raw
        .split('#')
        .next()
        .unwrap_or(raw)
        .split('?')
        .next()
        .unwrap_or(raw)
        .trim();

    if stripped.is_empty() || is_placeholder(stripped) || stripped.starts_with('/') {
        return None;
    }

    Some(stripped.to_string())
}

fn normalize_backtick_path(raw: &str) -> Option<String> {
    let s = raw.trim();
    if s.is_empty() || !s.contains('/') {
        return None;
    }

    // Reject URLs, schemes, absolute paths, scoped npm packages, or shell expressions.
    if s.starts_with('/')
        || s.starts_with('~')
        || s.starts_with('@')
        || s.starts_with('#')
        || s.starts_with("http://")
        || s.starts_with("https://")
        || s.starts_with("mailto:")
        || s.starts_with("file://")
        || s.contains("://")
    {
        return None;
    }

    // Reject anything with whitespace or shell/code metacharacters.
    if s.chars().any(|c| {
        c.is_whitespace()
            || matches!(
                c,
                '$' | '{'
                    | '}'
                    | '('
                    | ')'
                    | '|'
                    | ';'
                    | '&'
                    | '='
                    | '<'
                    | '>'
                    | ':'
                    | '\''
                    | '"'
                    | '!'
                    | '%'
                    | '+'
                    | ','
                    | '\\'
            )
    }) {
        return None;
    }

    if is_placeholder(s) {
        return None;
    }

    let lower = s.to_ascii_lowercase();
    if MIME_PREFIXES.iter().any(|p| lower.starts_with(p)) {
        return None;
    }

    // Skip common git ref prefixes
    if lower.starts_with("origin/")
        || lower.starts_with("upstream/")
        || lower.starts_with("refs/")
        || lower.starts_with("feat/")
        || lower.starts_with("fix/")
        || lower.starts_with("chore/")
    {
        return None;
    }

    // Require strong path signal so English pairs like `CI/CD`, `read/write`, or `owner/repo` aren't flagged.
    let explicit_rel = s.starts_with("./") || s.starts_with("../");
    let explicit_dir = s.ends_with('/');
    let dot_dir = s.starts_with('.') && !explicit_rel;
    let has_known_ext = has_known_extension(s);
    let has_glob = s.contains('*') || s.contains('?');
    let slash_count = s.chars().filter(|&c| c == '/').count();

    if explicit_rel || explicit_dir || dot_dir || has_known_ext || has_glob || slash_count >= 2 {
        Some(s.to_string())
    } else {
        None
    }
}

fn is_placeholder(s: &str) -> bool {
    let lower = s.to_ascii_lowercase();
    PLACEHOLDER_SEGMENTS.iter().any(|p| lower.contains(p))
}

fn has_known_extension(s: &str) -> bool {
    let last = s.rsplit('/').next().unwrap_or(s);
    let Some((_, ext)) = last.rsplit_once('.') else {
        return false;
    };
    KNOWN_EXTENSIONS.contains(&ext.to_ascii_lowercase().as_str())
}

fn path_exists(
    root: &Path,
    file_dir: &Path,
    target: &str,
    cached_repo_paths: &mut Option<Vec<String>>,
) -> bool {
    if target.contains('*') || target.contains('?') {
        let normalized = target.trim_start_matches("./").trim_end_matches('/');
        let Ok(glob) = Glob::new(normalized) else {
            return true;
        };
        let matcher = glob.compile_matcher();
        let repo_paths = cached_repo_paths.get_or_insert_with(|| collect_repo_paths(root));
        return repo_paths.iter().any(|p| matcher.is_match(p));
    }

    let cleaned = target.trim_end_matches('/');
    if target.starts_with("./") || target.starts_with("../") {
        let rel_to_file = file_dir.join(cleaned);
        if rel_to_file.exists() {
            return true;
        }
        let rel_to_root = root.join(cleaned.trim_start_matches("./"));
        return rel_to_root.exists();
    }

    if root.join(cleaned).exists() {
        return true;
    }
    file_dir.join(cleaned).exists()
}
