use std::fs;
use std::path::{Path, PathBuf};

use globset::{Glob, GlobSet, GlobSetBuilder};
use serde::Serialize;
use walkdir::{DirEntry, WalkDir};

use crate::config::Config;
use crate::tokens::estimate_tokens;

pub const SKIP_DIRS: &[&str] = &[
    ".git",
    "node_modules",
    "target",
    "dist",
    "build",
    "vendor",
    ".next",
    ".nuxt",
    "__pycache__",
    ".venv",
    "venv",
    "out",
    ".cache",
    "coverage",
    ".turbo",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum InstructionKind {
    Claude,
    Agents,
    Codex,
    CursorRules,
    CursorMdc,
    Copilot,
    Gemini,
    Skill,
}

impl InstructionKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Claude => "claude",
            Self::Agents => "agents",
            Self::Codex => "codex",
            Self::CursorRules => "cursorrules",
            Self::CursorMdc => "cursor-mdc",
            Self::Copilot => "copilot",
            Self::Gemini => "gemini",
            Self::Skill => "skill",
        }
    }

    pub fn is_top_level_agent_doc(&self) -> bool {
        matches!(
            self,
            Self::Claude
                | Self::Agents
                | Self::Codex
                | Self::CursorRules
                | Self::Copilot
                | Self::Gemini
        )
    }
}

#[derive(Debug, Clone)]
pub struct InstructionFile {
    pub path: PathBuf,
    pub rel_path: String,
    pub kind: InstructionKind,
    pub content: String,
    pub bytes: usize,
    pub tokens: usize,
}

pub fn discover_files(root: &Path, config: &Config) -> std::io::Result<Vec<InstructionFile>> {
    let exclude_set = build_exclude_set(root, config);
    let mut files = Vec::new();

    for entry in WalkDir::new(root)
        .follow_links(false)
        .into_iter()
        .filter_entry(|e| !is_skipped_dir(root, e))
        .filter_map(Result::ok)
    {
        if !entry.file_type().is_file() {
            continue;
        }

        let path = entry.path();
        let rel = match path.strip_prefix(root) {
            Ok(r) => to_forward_slash(r),
            Err(_) => continue,
        };

        if exclude_set.is_match(&rel) {
            continue;
        }

        let Some(kind) = classify_instruction_file(&rel) else {
            continue;
        };

        let content = match fs::read_to_string(path) {
            Ok(c) => c,
            Err(_) => continue,
        };
        let bytes = content.len();
        let tokens = estimate_tokens(&content);

        files.push(InstructionFile {
            path: path.to_path_buf(),
            rel_path: rel,
            kind,
            content,
            bytes,
            tokens,
        });
    }

    files.sort_by(|a, b| a.rel_path.cmp(&b.rel_path));
    Ok(files)
}

pub fn collect_repo_paths(root: &Path) -> Vec<String> {
    let mut paths = Vec::new();
    for entry in WalkDir::new(root)
        .follow_links(false)
        .into_iter()
        .filter_entry(|e| !is_skipped_dir(root, e))
        .filter_map(Result::ok)
    {
        if let Ok(rel) = entry.path().strip_prefix(root) {
            let s = to_forward_slash(rel);
            if !s.is_empty() {
                paths.push(s);
            }
        }
    }
    paths
}

fn is_skipped_dir(root: &Path, entry: &DirEntry) -> bool {
    if entry.path() == root || !entry.file_type().is_dir() {
        return false;
    }
    let Some(name) = entry.file_name().to_str() else {
        return false;
    };
    SKIP_DIRS.contains(&name)
}

fn build_exclude_set(root: &Path, config: &Config) -> GlobSet {
    let mut builder = GlobSetBuilder::new();

    for pat in &config.exclude {
        add_glob(&mut builder, pat);
    }

    let gitignore_path = root.join(".gitignore");
    if let Ok(raw) = fs::read_to_string(gitignore_path) {
        for line in raw.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with('!') {
                continue;
            }
            let normalized = trimmed.trim_start_matches('/');
            if normalized.is_empty() {
                continue;
            }
            if let Some(dir) = normalized.strip_suffix('/') {
                add_glob(&mut builder, &format!("{dir}/**"));
                add_glob(&mut builder, &format!("**/{dir}/**"));
            } else {
                add_glob(&mut builder, normalized);
                add_glob(&mut builder, &format!("**/{normalized}"));
                add_glob(&mut builder, &format!("{normalized}/**"));
            }
        }
    }

    builder.build().unwrap_or_else(|_| GlobSet::empty())
}

fn add_glob(builder: &mut GlobSetBuilder, pat: &str) {
    if let Ok(g) = Glob::new(pat) {
        builder.add(g);
    }
}

pub fn classify_instruction_file(rel_path: &str) -> Option<InstructionKind> {
    let file_name = rel_path.rsplit('/').next().unwrap_or(rel_path);

    if rel_path == ".github/copilot-instructions.md"
        || rel_path.ends_with("/.github/copilot-instructions.md")
    {
        return Some(InstructionKind::Copilot);
    }

    if (rel_path.starts_with(".cursor/rules/") || rel_path.contains("/.cursor/rules/"))
        && rel_path.ends_with(".mdc")
    {
        return Some(InstructionKind::CursorMdc);
    }

    match file_name {
        "CLAUDE.md" | "CLAUDE.local.md" => Some(InstructionKind::Claude),
        "AGENTS.md" => Some(InstructionKind::Agents),
        "CODEX.md" => Some(InstructionKind::Codex),
        ".cursorrules" => Some(InstructionKind::CursorRules),
        "GEMINI.md" => Some(InstructionKind::Gemini),
        "SKILL.md" => Some(InstructionKind::Skill),
        _ => None,
    }
}

pub fn to_forward_slash(path: &Path) -> String {
    path.components()
        .map(|c| c.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/")
}
