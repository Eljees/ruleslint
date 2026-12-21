/// Estimate LLM token count (calibrated to cl100k_base / Claude BPE).
///
/// Fast, deterministic, zero external data files.
pub fn estimate_tokens(text: &str) -> usize {
    if text.is_empty() {
        return 0;
    }

    let mut tokens: usize = 0;
    let mut ascii_word_len: usize = 0;

    for ch in text.chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' {
            ascii_word_len += 1;
        } else {
            if ascii_word_len > 0 {
                tokens += ascii_word_len.div_ceil(4);
                ascii_word_len = 0;
            }
            if ch == '\n' {
                tokens += 1;
            } else if ch.is_ascii_whitespace() {
                // Single spaces between words are usually merged into the next token.
            } else if ch.is_ascii_punctuation() {
                tokens += 1;
            } else {
                // Non-ASCII (CJK, emoji, accented symbols): ~1-2 tokens per scalar.
                tokens += if ch as u32 > 0x2E80 { 2 } else { 1 };
            }
        }
    }

    if ascii_word_len > 0 {
        tokens += ascii_word_len.div_ceil(4);
    }

    tokens.max(1)
}

pub fn percent_of_context(tokens: usize, context_window: usize) -> f64 {
    if context_window == 0 {
        return 0.0;
    }
    (tokens as f64 / context_window as f64) * 100.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_string_is_zero() {
        assert_eq!(estimate_tokens(""), 0);
    }

    #[test]
    fn estimates_english_and_code_reasonably() {
        let sample = "Always run `cargo test` before pushing to main.\n";
        let t = estimate_tokens(sample);
        assert!((8..=20).contains(&t), "unexpected token estimate: {t}");
    }

    #[test]
    fn percent_handles_zero_window() {
        assert_eq!(percent_of_context(1000, 0), 0.0);
        assert!((percent_of_context(2000, 200_000) - 1.0).abs() < 1e-6);
    }
}
