//! Helpers for the committed text of a transcription stream.

/// Tracks the committed text of one stream and yields the new part on each
/// update. Committed text only grows, so the new part is always a suffix.
#[derive(Default)]
pub struct CommittedText {
    text: String,
}

impl CommittedText {
    /// Takes the stream's current committed text and returns the part that
    /// was not seen before. Leading whitespace of the transcript is dropped.
    pub fn update(&mut self, committed: &str) -> &str {
        let committed = committed.trim_start();
        let old_len = self.text.len();
        match committed.get(old_len..) {
            Some(delta) if committed.starts_with(self.text.as_str()) => {
                self.text.push_str(delta);
                &self.text[old_len..]
            }
            _ => {
                log::warn!("Committed text changed instead of growing; ignoring the change");
                ""
            }
        }
    }

    pub fn as_str(&self) -> &str {
        &self.text
    }
}

/// Returns the end of `text`, at most about `max_chars` characters long,
/// starting at a word boundary.
pub fn tail(text: &str, max_chars: usize) -> &str {
    let text = text.trim();
    let n_chars = text.chars().count();
    if n_chars <= max_chars {
        return text;
    }
    let start = text
        .char_indices()
        .nth(n_chars - max_chars)
        .map(|(i, _)| i)
        .unwrap_or(0);
    let rest = &text[start..];
    if text[..start].ends_with(char::is_whitespace) {
        return rest;
    }
    match rest.find(char::is_whitespace) {
        Some(i) => rest[i..].trim_start(),
        None => rest,
    }
}

#[cfg(test)]
mod tests {
    use super::{tail, CommittedText};

    #[test]
    fn update_returns_only_new_text() {
        let mut t = CommittedText::default();
        assert_eq!(t.update("And so, my fellow Americ"), "And so, my fellow Americ");
        assert_eq!(t.update("And so, my fellow Americans, ask"), "ans, ask");
        assert_eq!(t.update("And so, my fellow Americans, ask"), "");
        assert_eq!(t.as_str(), "And so, my fellow Americans, ask");
    }

    #[test]
    fn update_drops_leading_whitespace() {
        let mut t = CommittedText::default();
        assert_eq!(t.update(" Hello"), "Hello");
        assert_eq!(t.update(" Hello world"), " world");
    }

    #[test]
    fn update_ignores_text_that_does_not_extend_the_old_text() {
        let mut t = CommittedText::default();
        t.update("Hello world");
        assert_eq!(t.update("Hello"), "");
        assert_eq!(t.update("Goodbye world, friend"), "");
        assert_eq!(t.as_str(), "Hello world");
    }

    #[test]
    fn tail_keeps_short_text() {
        assert_eq!(tail("  Hello world ", 20), "Hello world");
    }

    #[test]
    fn tail_cuts_at_a_word_boundary() {
        assert_eq!(tail("one two three four", 9), "four");
        assert_eq!(tail("one two three four", 10), "three four");
    }
}
