//! Splits a word into initial + nucleus + coda and applies spelling rules.

use std::ops::Range;

use crate::ToneStyle;
use crate::chars::{Letter, Mark, Tone};

/// "kr" and "đr" cover place names such as Krông Pắc, Đrăng.
const INITIALS: &[&str] = &[
    "", "b", "c", "ch", "d", "đ", "đr", "g", "gh", "gi", "h", "k", "kh", "kr", "l", "m", "n", "ng",
    "ngh", "nh", "p", "ph", "qu", "r", "s", "t", "th", "tr", "v", "x",
];

/// "k" covers place names such as Đắk Lắk.
const CODAS: &[&str] = &["", "c", "ch", "k", "m", "n", "ng", "nh", "p", "t"];

/// Nuclei that may be followed by a coda. Includes half-typed forms ("ie",
/// "uo", ...) so that keys may come in any order: "tienges" gives "tiếng".
const OPEN_OR_CLOSED: &[&str] = &[
    "a", "ă", "â", "e", "ê", "i", "ie", "iê", "o", "ô", "ơ", "oa", "oă", "oe", "oo", "u", "ư",
    "ua", "uâ", "ue", "uê", "uo", "uô", "uơ", "ưo", "ươ", "uy", "uye", "uyê", "y", "ye", "yê",
];

/// Nuclei that always end the syllable.
const OPEN_ONLY: &[&str] = &[
    "ai", "ao", "au", "ay", "âu", "ây", "eo", "eu", "êu", "ia", "ieu", "iêu", "iu", "oai", "oao",
    "oay", "oeo", "oi", "ôi", "ơi", "ưa", "uay", "uây", "ui", "ưi", "uoi", "uôi", "ươi", "uou",
    "ươu", "uu", "ưu", "uya", "uyu", "yeu", "yêu",
];

pub struct Syllable<'a> {
    letters: &'a [Letter],
    pub nucleus: Range<usize>,
}

impl<'a> Syllable<'a> {
    pub fn parse(letters: &'a [Letter]) -> Self {
        let mut start = letters
            .iter()
            .position(|l| l.is_vowel())
            .unwrap_or(letters.len());
        let base = |i: usize| letters.get(i).map(|l| l.base);
        let is_vowel = |i: usize| letters.get(i).is_some_and(|l| l.is_vowel());
        // The u of "qu" and the i of "gi" + vowel belong to the initial.
        if start == 1
            && ((base(0) == Some('q') && base(1) == Some('u'))
                || (base(0) == Some('g') && base(1) == Some('i') && is_vowel(2)))
        {
            start = 2;
        }
        let len = letters[start..].iter().take_while(|l| l.is_vowel()).count();
        Self {
            letters,
            nucleus: start..start + len,
        }
    }

    pub fn is_valid(&self) -> bool {
        let nucleus = self.text(self.nucleus.clone());
        let coda = self.coda();
        self.has_valid_initial()
            && (OPEN_OR_CLOSED.contains(&nucleus.as_str()) && CODAS.contains(&coda.as_str())
                || OPEN_ONLY.contains(&nucleus.as_str()) && coda.is_empty())
    }

    pub fn has_valid_initial(&self) -> bool {
        INITIALS.contains(&self.initial().as_str())
    }

    /// Syllables closed by a stop consonant only take sắc and nặng.
    pub fn allows_tone(&self, tone: Tone) -> bool {
        !matches!(self.coda().as_str(), "c" | "ch" | "k" | "p" | "t")
            || matches!(tone, Tone::Acute | Tone::Dot)
    }

    /// "huơ", "thuở", "khuơ" exist, unlike "buơ" or "luơ".
    pub fn initial_takes_plain_uo(&self) -> bool {
        matches!(self.initial().as_str(), "h" | "th" | "kh")
    }

    /// Index of the letter that carries the tone.
    pub fn tone_index(&self, style: ToneStyle) -> Option<usize> {
        let Range { start, end } = self.nucleus;
        if let Some(i) = (start..end)
            .rev()
            .find(|&i| self.letters[i].mark != Mark::None)
        {
            return Some(i);
        }
        let closed = end < self.letters.len();
        match end - start {
            0 => None,
            1 => Some(start),
            2 if closed => Some(start + 1),
            2 => {
                let glide = matches!(self.text(start..end).as_str(), "oa" | "oe" | "uy");
                Some(start + usize::from(glide && style == ToneStyle::Modern))
            }
            _ => Some(start + 1),
        }
    }

    fn initial(&self) -> String {
        self.text(0..self.nucleus.start)
    }

    fn coda(&self) -> String {
        self.text(self.nucleus.end..self.letters.len())
    }

    fn text(&self, range: Range<usize>) -> String {
        self.letters[range].iter().map(|l| l.marked()).collect()
    }
}
