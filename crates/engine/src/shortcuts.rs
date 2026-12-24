//! User-defined abbreviations, e.g. "vn" for "Việt Nam".

use std::collections::HashMap;

use crate::MAX_WORD_LEN;

pub const MAX_TEXT_LEN: usize = 500;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Shortcuts(HashMap<String, String>);

impl Shortcuts {
    /// Letters only, because a shortcut must be a single word while typing.
    pub fn normalize_key(key: &str) -> Option<String> {
        let key = key.trim().to_lowercase();
        let valid = !key.is_empty()
            && key.chars().count() < MAX_WORD_LEN
            && key.chars().all(char::is_alphabetic);
        valid.then_some(key)
    }

    /// Control characters are refused: a line break typed into a terminal or
    /// a chat box would run or send whatever stands before it.
    pub fn normalize_text(text: &str) -> Option<String> {
        let text = text.trim();
        let valid = !text.is_empty()
            && text.chars().count() <= MAX_TEXT_LEN
            && !text.chars().any(char::is_control);
        valid.then(|| text.to_string())
    }

    /// Invalid entries are skipped; the last of several equal keys wins.
    pub fn new<'a>(entries: impl IntoIterator<Item = (&'a str, &'a str)>) -> Self {
        Self(
            entries
                .into_iter()
                .filter_map(|(k, t)| Some((Self::normalize_key(k)?, Self::normalize_text(t)?)))
                .collect(),
        )
    }

    /// vn -> Việt Nam, VN -> VIỆT NAM, and a leading capital is kept.
    pub(crate) fn expand(&self, typed: &str) -> Option<String> {
        if self.0.is_empty() {
            return None;
        }
        let text = self.0.get(&typed.to_lowercase())?;
        let mut letters = typed.chars();
        let first_upper = letters.next()?.is_uppercase();
        let rest = letters.as_str();
        if first_upper && !rest.is_empty() && rest.chars().all(char::is_uppercase) {
            return Some(text.to_uppercase());
        }
        if first_upper {
            let mut chars = text.chars();
            let first = chars.next()?.to_uppercase();
            return Some(first.chain(chars).collect());
        }
        Some(text.clone())
    }
}
