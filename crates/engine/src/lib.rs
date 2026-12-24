//! Vietnamese Telex composition engine.
//!
//! The engine never touches the OS. The caller feeds it keystrokes and applies
//! the returned [`Edit`] to the focused text field. Typed text lives in memory
//! only for the current word and is dropped at every word boundary.

mod chars;
mod shortcuts;
mod syllable;

use chars::{Letter, Mark, Tone};
use syllable::Syllable;

pub use shortcuts::{MAX_TEXT_LEN, Shortcuts};

/// Longer runs of letters cannot be Vietnamese; stop tracking them.
const MAX_WORD_LEN: usize = 32;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum InputMethod {
    #[default]
    Telex,
    /// Like Telex, but a `w` with no vowel to modify stays a `w`.
    SimpleTelex,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ToneStyle {
    /// hoà, khoẻ, thuý
    #[default]
    Modern,
    /// hòa, khỏe, thúy
    Classic,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Options {
    pub method: InputMethod,
    pub tone_style: ToneStyle,
}

/// What the caller must do with the keystroke it just reported.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Edit {
    /// Let the original keystroke reach the application.
    PassThrough,
    /// Swallow the keystroke, delete `backspaces` characters, insert `text`.
    Replace { backspaces: usize, text: String },
    /// Delete and insert first, then let the original keystroke through.
    ReplaceThenPass { backspaces: usize, text: String },
}

#[derive(Debug)]
pub struct Engine {
    options: Options,
    letters: Vec<Letter>,
    tone: Tone,
    /// A tone was cancelled (`ass` -> `as`): take the rest of the word as is.
    literal: bool,
    /// A mark was cancelled (`ooo` -> `oo`): tones still work (`xoóng`).
    marks_off: bool,
    shortcuts: Shortcuts,
    /// Keys of the current word as typed; `None` once Backspace was used.
    raw: Option<String>,
    /// The word does not continue other text, as in "example.vn".
    standalone: bool,
}

impl Default for Engine {
    fn default() -> Self {
        Self::new(Options::default())
    }
}

impl Engine {
    pub fn new(options: Options) -> Self {
        Self {
            options,
            letters: Vec::new(),
            tone: Tone::None,
            literal: false,
            marks_off: false,
            shortcuts: Shortcuts::default(),
            raw: Some(String::new()),
            standalone: true,
        }
    }

    /// Changes options and forgets the current word.
    pub fn set_options(&mut self, options: Options) {
        self.options = options;
        self.reset();
    }

    pub fn set_shortcuts(&mut self, shortcuts: Shortcuts) {
        self.shortcuts = shortcuts;
        self.reset();
    }

    /// Forgets the current word. Call on focus change, mouse click, arrow keys
    /// and anything else that may move the caret.
    pub fn reset(&mut self) {
        self.letters.clear();
        self.tone = Tone::None;
        self.literal = false;
        self.marks_off = false;
        self.raw = Some(String::new());
        self.standalone = true;
    }

    /// The current word as it should appear on screen.
    pub fn word(&self) -> String {
        let tone_at = if self.tone == Tone::None {
            None
        } else {
            Syllable::parse(&self.letters).tone_index(self.options.tone_style)
        };
        self.letters
            .iter()
            .enumerate()
            .map(|(i, letter)| {
                let tone = if Some(i) == tone_at {
                    self.tone
                } else {
                    Tone::None
                };
                letter.render(tone)
            })
            .collect()
    }

    /// Handles a typed character. Anything but an ASCII letter ends the word.
    pub fn type_char(&mut self, c: char) -> Edit {
        if !c.is_ascii_alphabetic() {
            return self.end_word(c);
        }
        if self.letters.len() >= MAX_WORD_LEN {
            self.reset();
            self.literal = true;
            self.standalone = false;
        }

        if let Some(raw) = &mut self.raw {
            raw.push(c);
        }
        let before = self.word();
        if self.literal || !self.apply_modifier(c) {
            self.push(c);
        }
        let after = self.word();

        if after.strip_prefix(before.as_str()) == Some(c.encode_utf8(&mut [0; 4])) {
            return Edit::PassThrough;
        }
        diff(&before, &after)
    }

    /// Handles the Backspace key.
    pub fn backspace(&mut self) -> Edit {
        let before = self.word();
        let tone_at = Syllable::parse(&self.letters).tone_index(self.options.tone_style);
        if self.letters.pop().is_none() {
            // The caret moved back into text we know nothing about.
            self.standalone = false;
            return Edit::PassThrough;
        }
        // Deleting the letter that carries the tone deletes the tone with it.
        if tone_at.is_none_or(|i| i >= self.letters.len()) {
            self.tone = Tone::None;
        }
        self.literal = false;
        self.marks_off = false;
        self.raw = self.letters.is_empty().then(String::new);

        match diff(&before, &self.word()) {
            Edit::Replace {
                backspaces: 1,
                text,
            } if text.is_empty() => Edit::PassThrough,
            edit => edit,
        }
    }

    fn end_word(&mut self, c: char) -> Edit {
        let word = self.word();
        let expanded = if self.standalone && !word.is_empty() && ends_shortcut(c) {
            let raw = self.raw.as_deref().unwrap_or_default();
            self.shortcuts
                .expand(raw)
                .or_else(|| self.shortcuts.expand(&word))
        } else {
            None
        };
        self.reset();
        self.standalone = c.is_whitespace() || matches!(c, '(' | '[' | '{' | '"' | '\'');
        match expanded.map(|text| diff(&word, &text)) {
            Some(Edit::Replace { backspaces, text }) => Edit::ReplaceThenPass { backspaces, text },
            _ => Edit::PassThrough,
        }
    }

    fn push(&mut self, c: char) {
        self.letters.push(Letter::plain(c));
        if !self.literal && !self.marks_off {
            self.complete_uo_horn();
        }
    }

    /// `uơ`/`ưo` followed by another letter can only be `ươ`.
    fn complete_uo_horn(&mut self) {
        let syllable = Syllable::parse(&self.letters);
        let start = syllable.nucleus.start;
        if start + 2 >= self.letters.len() || syllable.nucleus.len() < 2 {
            return;
        }
        let (u, o) = (self.letters[start], self.letters[start + 1]);
        let one_horn = matches!(
            (u.mark, o.mark),
            (Mark::Horn, Mark::None) | (Mark::None, Mark::Horn)
        );
        if u.base == 'u' && o.base == 'o' && one_horn {
            self.letters[start].mark = Mark::Horn;
            self.letters[start + 1].mark = Mark::Horn;
        }
    }

    /// Tries to use the key as a tone or mark. Returns false if it is a letter.
    fn apply_modifier(&mut self, c: char) -> bool {
        let key = c.to_ascii_lowercase();
        if let Some(tone) = Tone::from_telex(key) {
            return self.apply_tone(tone, c);
        }
        if self.marks_off {
            return false;
        }
        match key {
            'z' => {
                let had_tone = self.tone != Tone::None;
                self.tone = Tone::None;
                had_tone
            }
            'd' => self.apply_stroke(c),
            'a' | 'e' | 'o' => self.apply_circumflex(key, c),
            'w' => self.apply_w(c),
            _ => false,
        }
    }

    fn apply_tone(&mut self, tone: Tone, c: char) -> bool {
        if self.tone == tone {
            self.tone = Tone::None;
            self.literal = true;
            self.push(c);
            return true;
        }
        let syllable = Syllable::parse(&self.letters);
        if !syllable.is_valid() || !syllable.allows_tone(tone) {
            return false;
        }
        self.tone = tone;
        true
    }

    fn apply_stroke(&mut self, c: char) -> bool {
        let Some(first) = self.letters.first().copied() else {
            return false;
        };
        if first.base != 'd' {
            return false;
        }
        if first.mark == Mark::Stroke {
            self.letters[0].mark = Mark::None;
            self.cancel_mark(c);
            return true;
        }
        // `dd` always works so that abbreviations such as "đc", "đt" do too.
        if self.letters.len() > 1 && !Syllable::parse(&self.letters).is_valid() {
            return false;
        }
        self.letters[0].mark = Mark::Stroke;
        true
    }

    fn apply_circumflex(&mut self, base: char, c: char) -> bool {
        let nucleus = Syllable::parse(&self.letters).nucleus;
        let Some(i) = nucleus
            .clone()
            .rev()
            .find(|&i| self.letters[i].base == base)
        else {
            return false;
        };
        if self.letters[i].mark == Mark::Circumflex {
            self.letters[i].mark = Mark::None;
            self.cancel_mark(c);
            return true;
        }
        let mut next = self.letters.clone();
        next[i].mark = Mark::Circumflex;
        // ươ + o -> uô
        if i > nucleus.start && next[i - 1].mark == Mark::Horn {
            next[i - 1].mark = Mark::None;
        }
        self.accept_if_valid(next)
    }

    fn apply_w(&mut self, c: char) -> bool {
        let syllable = Syllable::parse(&self.letters);
        let nucleus = syllable.nucleus.clone();
        if nucleus.is_empty() {
            if self.options.method == InputMethod::SimpleTelex || !syllable.has_valid_initial() {
                return false;
            }
            self.letters.push(Letter::u_horn_from_w(c));
            return true;
        }

        let bases: String = self.letters[nucleus.clone()]
            .iter()
            .map(|l| l.base)
            .collect();
        let mut next = self.letters.clone();
        let mut set = |offset: usize, mark: Mark| next[nucleus.start + offset].mark = mark;
        if let Some(i) = bases.find("uo") {
            // "thuở", "huơ": the u stays plain until another letter follows.
            let keep_u = nucleus.end == self.letters.len()
                && nucleus.len() == 2
                && self.letters[nucleus.start].mark == Mark::None
                && syllable.initial_takes_plain_uo();
            if !keep_u {
                set(i, Mark::Horn);
            }
            set(i + 1, Mark::Horn);
        } else if let Some(i) = bases.find("ua").or_else(|| bases.find("uu")) {
            set(i, Mark::Horn);
        } else if let Some(i) = bases.find('a') {
            set(i, Mark::Breve);
        } else if let Some(i) = bases.find('o').or_else(|| bases.find('u')) {
            set(i, Mark::Horn);
        } else {
            return false;
        }

        if next != self.letters {
            return self.accept_if_valid(next);
        }

        // Already marked: the second w cancels the first.
        if let Some(i) = nucleus.clone().find(|&i| self.letters[i].from_w) {
            self.letters[i] = Letter::plain(if self.letters[i].upper { 'W' } else { 'w' });
            self.tone = Tone::None;
            // Keep any letters typed since, then the w that cancelled.
            if i + 1 < self.letters.len() {
                self.cancel_mark(c);
            }
            self.marks_off = true;
            return true;
        }
        for i in nucleus {
            self.letters[i].mark = Mark::None;
        }
        self.cancel_mark(c);
        true
    }

    fn cancel_mark(&mut self, c: char) {
        self.marks_off = true;
        self.push(c);
    }

    fn accept_if_valid(&mut self, next: Vec<Letter>) -> bool {
        let valid = Syllable::parse(&next).is_valid();
        if valid {
            self.letters = next;
        }
        valid
    }
}

fn ends_shortcut(c: char) -> bool {
    c.is_whitespace() || matches!(c, '.' | ',' | ';' | ':' | '!' | '?' | ')' | '"')
}

fn diff(before: &str, after: &str) -> Edit {
    let common = before
        .chars()
        .zip(after.chars())
        .take_while(|(a, b)| a == b)
        .count();
    Edit::Replace {
        backspaces: before.chars().count() - common,
        text: after.chars().skip(common).collect(),
    }
}
