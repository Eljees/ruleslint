use std::sync::OnceLock;

use regex::Regex;

use crate::discovery::InstructionKind;
use crate::rules::{Diagnostic, LintContext, Severity};

const MAX_DESCRIPTION_CHARS: usize = 500;

fn pipe_to_shell_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?i)\b(curl|wget)\b[^\n|]*\|\s*(?:sudo\s+)?(?:ba|z|da|a)?sh\b")
            .expect("valid pipe-to-shell regex")
    })
}

pub fn check(ctx: &LintContext) -> Vec<Diagnostic> {
    let mut diagnostics = Vec::new();

    for file in &ctx.files {
        if file.kind != InstructionKind::Skill {
            continue;
        }

        // 1. Frontmatter validation
        validate_frontmatter(&file.rel_path, &file.content, &mut diagnostics);

        // 2. Hidden / zero-width Unicode characters & unguarded remote pipe-to-shell
        for (idx, line) in file.content.lines().enumerate() {
            let line_no = idx + 1;

            for (char_idx, ch) in line.chars().enumerate() {
                if is_suspicious_hidden_char(ch, idx == 0 && char_idx == 0) {
                    diagnostics.push(Diagnostic {
                        rule_id: "RL005".to_string(),
                        rule_name: "skill-hygiene-safety".to_string(),
                        severity: Severity::Error,
                        file: file.rel_path.clone(),
                        line: Some(line_no),
                        message: format!(
                            "Suspicious hidden/zero-width Unicode character U+{:04X} detected",
                            ch as u32
                        ),
                        suggestion: Some(
                            "Remove hidden or bidirectional control characters from SKILL.md."
                                .to_string(),
                        ),
                    });
                    break;
                }
            }

            if pipe_to_shell_re().is_match(line) {
                diagnostics.push(Diagnostic {
                    rule_id: "RL005".to_string(),
                    rule_name: "skill-hygiene-safety".to_string(),
                    severity: Severity::Error,
                    file: file.rel_path.clone(),
                    line: Some(line_no),
                    message: "Unguarded remote pipe-to-shell pattern (`curl|wget ... | sh/bash`) detected".to_string(),
                    suggestion: Some(
                        "Download, verify checksum/signature, and inspect scripts before executing."
                            .to_string(),
                    ),
                });
            }
        }
    }

    diagnostics
}

fn validate_frontmatter(rel_path: &str, content: &str, out: &mut Vec<Diagnostic>) {
    let normalized = content.strip_prefix('\u{FEFF}').unwrap_or(content);
    let mut lines = normalized.lines();

    let Some(first) = lines.next() else {
        out.push(Diagnostic {
            rule_id: "RL005".to_string(),
            rule_name: "skill-hygiene-safety".to_string(),
            severity: Severity::Error,
            file: rel_path.to_string(),
            line: Some(1),
            message: "SKILL.md is empty and missing required YAML frontmatter".to_string(),
            suggestion: Some("Add YAML frontmatter with `name` and `description`.".to_string()),
        });
        return;
    };

    if first.trim() != "---" {
        out.push(Diagnostic {
            rule_id: "RL005".to_string(),
            rule_name: "skill-hygiene-safety".to_string(),
            severity: Severity::Error,
            file: rel_path.to_string(),
            line: Some(1),
            message: "SKILL.md is missing YAML frontmatter (`---`)".to_string(),
            suggestion: Some(
                "Start SKILL.md with `---`, `name`, `description`, and closing `---`.".to_string(),
            ),
        });
        return;
    }

    let mut fm_lines = Vec::new();
    let mut closed = false;
    for line in lines {
        if line.trim() == "---" {
            closed = true;
            break;
        }
        fm_lines.push(line);
    }

    if !closed {
        out.push(Diagnostic {
            rule_id: "RL005".to_string(),
            rule_name: "skill-hygiene-safety".to_string(),
            severity: Severity::Error,
            file: rel_path.to_string(),
            line: Some(1),
            message: "SKILL.md YAML frontmatter is not closed with `---`".to_string(),
            suggestion: Some("Close the YAML frontmatter block with `---`.".to_string()),
        });
        return;
    }

    let fm_str = fm_lines.join("\n");
    let parsed: serde_yaml::Value = match serde_yaml::from_str(&fm_str) {
        Ok(v) => v,
        Err(err) => {
            out.push(Diagnostic {
                rule_id: "RL005".to_string(),
                rule_name: "skill-hygiene-safety".to_string(),
                severity: Severity::Error,
                file: rel_path.to_string(),
                line: Some(1),
                message: format!("Invalid YAML frontmatter in SKILL.md: {err}"),
                suggestion: Some("Fix the YAML syntax in the frontmatter block.".to_string()),
            });
            return;
        }
    };

    let name = parsed
        .get("name")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .unwrap_or("");
    if name.is_empty() {
        out.push(Diagnostic {
            rule_id: "RL005".to_string(),
            rule_name: "skill-hygiene-safety".to_string(),
            severity: Severity::Error,
            file: rel_path.to_string(),
            line: Some(1),
            message: "SKILL.md frontmatter is missing required `name` field".to_string(),
            suggestion: Some("Add `name: your-skill-name` to the YAML frontmatter.".to_string()),
        });
    }

    let description = parsed
        .get("description")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .unwrap_or("");
    if description.is_empty() {
        out.push(Diagnostic {
            rule_id: "RL005".to_string(),
            rule_name: "skill-hygiene-safety".to_string(),
            severity: Severity::Warning,
            file: rel_path.to_string(),
            line: Some(1),
            message: "SKILL.md frontmatter is missing `description` field".to_string(),
            suggestion: Some(
                "Add a concise `description` (<= 500 chars) to frontmatter.".to_string(),
            ),
        });
    } else if description.chars().count() > MAX_DESCRIPTION_CHARS {
        out.push(Diagnostic {
            rule_id: "RL005".to_string(),
            rule_name: "skill-hygiene-safety".to_string(),
            severity: Severity::Warning,
            file: rel_path.to_string(),
            line: Some(1),
            message: format!(
                "SKILL.md `description` is {} chars (exceeds {MAX_DESCRIPTION_CHARS} chars)",
                description.chars().count()
            ),
            suggestion: Some(
                "Shorten frontmatter `description` to <= 500 chars to save skill-discovery context."
                    .to_string(),
            ),
        });
    }
}

fn is_suspicious_hidden_char(ch: char, is_start_of_file: bool) -> bool {
    let code = ch as u32;
    if code == 0xFEFF && is_start_of_file {
        return false;
    }
    matches!(
        code,
        0x200B..=0x200F
            | 0x202A..=0x202E
            | 0x2060..=0x2064
            | 0x2066..=0x206F
            | 0xFEFF
            | 0xE0000..=0xE007F
    )
}
