use std::env;

use serde_json::{json, Value};
use thiserror::Error;

use crate::cli::AiProvider;
use crate::discovery::InstructionFile;

pub const DEFAULT_ANTHROPIC_MODEL: &str = "claude-sonnet-4-20250514";
pub const DEFAULT_OPENAI_MODEL: &str = "gpt-4o-mini";

#[derive(Debug, Error)]
pub enum AuditError {
    #[error("missing required environment variable `{0}` for AI semantic audit")]
    MissingApiKey(&'static str),
    #[error("no agent instruction files found to audit")]
    NoFiles,
    #[error("AI API request failed: {0}")]
    Http(String),
    #[error("unexpected AI API response format: {0}")]
    InvalidResponse(String),
}

pub fn run_audit(
    files: &[InstructionFile],
    provider: AiProvider,
    model: Option<&str>,
) -> Result<String, AuditError> {
    if files.is_empty() {
        return Err(AuditError::NoFiles);
    }

    let prompt = build_audit_prompt(files);

    match provider {
        AiProvider::Anthropic => {
            let api_key = read_required_env("ANTHROPIC_API_KEY")?;
            let model_id = model.unwrap_or(DEFAULT_ANTHROPIC_MODEL);
            call_anthropic(&api_key, model_id, &prompt)
        }
        AiProvider::Openai => {
            let api_key = read_required_env("OPENAI_API_KEY")?;
            let model_id = model.unwrap_or(DEFAULT_OPENAI_MODEL);
            call_openai(&api_key, model_id, &prompt)
        }
    }
}

fn read_required_env(name: &'static str) -> Result<String, AuditError> {
    match env::var(name) {
        Ok(val) if !val.trim().is_empty() => Ok(val),
        _ => Err(AuditError::MissingApiKey(name)),
    }
}

fn build_audit_prompt(files: &[InstructionFile]) -> String {
    let mut prompt = String::from(
        "You are auditing AI coding agent instruction files (CLAUDE.md, AGENTS.md, .cursorrules, SKILL.md, etc.) for a software repository.\n\
         Analyze the files below and report:\n\
         1. Subtle semantic contradictions across files or sections.\n\
         2. Vague, redundant, or low-signal instructions wasting context tokens.\n\
         3. Concrete, concise rewrite suggestions.\n\
         Be direct and cite exact filenames.\n\n",
    );

    for f in files {
        prompt.push_str(&format!(
            "=== FILE: {} (kind: {}, ~{} tokens) ===\n{}\n\n",
            f.rel_path,
            f.kind.as_str(),
            f.tokens,
            f.content
        ));
    }

    prompt
}

fn call_anthropic(api_key: &str, model: &str, prompt: &str) -> Result<String, AuditError> {
    let payload = json!({
        "model": model,
        "max_tokens": 2048,
        "messages": [
            {
                "role": "user",
                "content": prompt
            }
        ]
    });

    let response = ureq::post("https://api.anthropic.com/v1/messages")
        .set("x-api-key", api_key)
        .set("anthropic-version", "2023-06-01")
        .set("content-type", "application/json")
        .send_json(payload)
        .map_err(|e| AuditError::Http(e.to_string()))?;

    let body: Value = response
        .into_json()
        .map_err(|e| AuditError::InvalidResponse(e.to_string()))?;

    let text = body
        .get("content")
        .and_then(|c| c.as_array())
        .and_then(|arr| {
            let parts: Vec<&str> = arr
                .iter()
                .filter_map(|item| item.get("text").and_then(|t| t.as_str()))
                .collect();
            if parts.is_empty() {
                None
            } else {
                Some(parts.join("\n"))
            }
        })
        .ok_or_else(|| AuditError::InvalidResponse("missing content[].text field".to_string()))?;

    Ok(text)
}

fn call_openai(api_key: &str, model: &str, prompt: &str) -> Result<String, AuditError> {
    let payload = json!({
        "model": model,
        "messages": [
            {
                "role": "system",
                "content": "You are a concise, precise auditor of AI coding agent instruction files."
            },
            {
                "role": "user",
                "content": prompt
            }
        ]
    });

    let response = ureq::post("https://api.openai.com/v1/chat/completions")
        .set("Authorization", &format!("Bearer {api_key}"))
        .set("content-type", "application/json")
        .send_json(payload)
        .map_err(|e| AuditError::Http(e.to_string()))?;

    let body: Value = response
        .into_json()
        .map_err(|e| AuditError::InvalidResponse(e.to_string()))?;

    let text = body
        .get("choices")
        .and_then(|c| c.as_array())
        .and_then(|arr| arr.first())
        .and_then(|first| first.get("message"))
        .and_then(|msg| msg.get("content"))
        .and_then(|c| c.as_str())
        .map(str::to_string)
        .ok_or_else(|| {
            AuditError::InvalidResponse("missing choices[0].message.content field".to_string())
        })?;

    Ok(text)
}
