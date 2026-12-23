use std::collections::{BTreeMap, HashMap};

use crate::discovery::InstructionFile;
use crate::rules::{iter_lines_with_fence_state, Diagnostic, LintContext, Severity};
use crate::tokens::estimate_tokens;

/// Blocks shorter than either threshold (after normalization) are treated as boilerplate.
const MIN_CHARS: usize = 40;
const MIN_WORDS: usize = 6;

/// A bullet or paragraph, with wrapped continuation lines joined.
struct Block {
    line: usize,
    text: String,
}

pub fn check(ctx: &LintContext) -> Vec<Diagnostic> {
    let mut files: Vec<&InstructionFile> = ctx.files.iter().collect();
    // Canonical preference: closest to the root, then shortest path.
    files.sort_by_key(|f| {
        (
            f.rel_path.matches('/').count(),
            f.rel_path.len(),
            f.rel_path.as_str(),
        )
    });

    let mut seen: HashMap<String, Vec<(&str, usize)>> = HashMap::new();
    let mut duplicates: BTreeMap<(&str, usize), Diagnostic> = BTreeMap::new();

    for file in files {
        for block in blocks(&file.content) {
            let Some(key) = normalize(&block.text) else {
                continue;
            };
            let occurrences = seen.entry(key).or_default();
            // Repeats inside a single file are out of scope; report once per file.
            if occurrences.iter().any(|(path, _)| *path == file.rel_path) {
                continue;
            }
            if let Some(&(canonical, canonical_line)) = occurrences.first() {
                let tokens = estimate_tokens(&block.text);
                duplicates.insert(
                    (file.rel_path.as_str(), block.line),
                    Diagnostic {
                        rule_id: "RL007".to_string(),
                        rule_name: "duplicate-rule-monorepo".to_string(),
                        severity: Severity::Warning,
                        file: file.rel_path.clone(),
                        line: Some(block.line),
                        message: format!(
                            "Rule duplicates {canonical}:{canonical_line} (~{tokens} tokens of duplicate overhead)"
                        ),
                        suggestion: Some(format!(
                            "Keep the rule in `{canonical}` and remove or cross-reference this copy."
                        )),
                    },
                );
            }
            occurrences.push((&file.rel_path, block.line));
        }
    }

    duplicates.into_values().collect()
}

/// Split markdown into bullets, table rows and paragraphs. Code fences, headings and
/// YAML frontmatter are excluded.
fn blocks(content: &str) -> Vec<Block> {
    let frontmatter_end = frontmatter_end(content);
    let mut out = Vec::new();
    let mut current: Option<Block> = None;

    for (line_no, line, in_fence) in iter_lines_with_fence_state(content) {
        let trimmed = line.trim();
        if in_fence || line_no <= frontmatter_end || trimmed.is_empty() || trimmed.starts_with('#')
        {
            out.extend(current.take());
            continue;
        }

        let item = strip_list_marker(trimmed);
        let table_row = trimmed.starts_with('|');
        match current.as_mut() {
            Some(block) if item.is_none() && !table_row => {
                block.text.push(' ');
                block.text.push_str(trimmed);
            }
            _ => {
                out.extend(current.take());
                current = Some(Block {
                    line: line_no,
                    text: item.unwrap_or(trimmed).to_string(),
                });
            }
        }
    }

    out.extend(current);
    out
}

/// Line number of the closing `---` of leading frontmatter, or 0 when there is none.
fn frontmatter_end(content: &str) -> usize {
    let mut lines = content.lines();
    if lines.next().map(str::trim_end) != Some("---") {
        return 0;
    }
    lines
        .position(|l| l.trim_end() == "---")
        .map_or(0, |idx| idx + 2)
}

fn strip_list_marker(line: &str) -> Option<&str> {
    if let Some(rest) = ["- ", "* ", "+ "].iter().find_map(|m| line.strip_prefix(m)) {
        return Some(rest.trim_start());
    }
    let after_digits = line.trim_start_matches(|c: char| c.is_ascii_digit());
    if after_digits.len() == line.len() {
        return None;
    }
    after_digits
        .strip_prefix(". ")
        .or_else(|| after_digits.strip_prefix(") "))
        .map(str::trim_start)
}

/// Comparison key: lowercased with collapsed whitespace; `None` for boilerplate.
fn normalize(text: &str) -> Option<String> {
    let words: Vec<String> = text.split_whitespace().map(str::to_lowercase).collect();
    let key = words.join(" ");
    (words.len() >= MIN_WORDS && key.chars().count() >= MIN_CHARS).then_some(key)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts(content: &str) -> Vec<(usize, String)> {
        blocks(content)
            .into_iter()
            .map(|b| (b.line, b.text))
            .collect()
    }

    #[test]
    fn joins_wrapped_lines_and_strips_markers() {
        assert_eq!(
            texts("- one two\n  three\n2) four\n\nfive\nsix\n"),
            vec![
                (1, "one two three".to_string()),
                (3, "four".to_string()),
                (5, "five six".to_string()),
            ]
        );
    }

    #[test]
    fn skips_frontmatter_headings_and_fences() {
        let content = "---\ndescription: x\n---\n# Title\n```bash\ncargo test\n```\nbody\n";
        assert_eq!(texts(content), vec![(8, "body".to_string())]);
    }

    #[test]
    fn normalize_ignores_case_and_spacing_and_drops_short_text() {
        assert_eq!(
            normalize("Always  run the FULL test suite before every commit"),
            normalize("always run the full test suite before every commit")
        );
        assert_eq!(normalize("run the tests before you commit"), None);
        assert_eq!(
            normalize("supercalifragilisticexpialidocious_identifier_name only"),
            None
        );
    }
}
