//! Letters, marks, tones, and their precomposed (NFC) Unicode forms.

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mark {
    #[default]
    None,
    Circumflex,
    Breve,
    Horn,
    Stroke,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tone {
    #[default]
    None,
    Grave,
    Acute,
    Hook,
    Tilde,
    Dot,
}

impl Tone {
    pub fn from_telex(key: char) -> Option<Self> {
        Some(match key {
            'f' => Self::Grave,
            's' => Self::Acute,
            'r' => Self::Hook,
            'x' => Self::Tilde,
            'j' => Self::Dot,
            _ => return None,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Letter {
    /// Lowercase ASCII letter without any mark.
    pub base: char,
    pub mark: Mark,
    pub upper: bool,
    /// This ư was produced by a lone `w`, so cancelling it gives `w` back.
    pub from_w: bool,
}

impl Letter {
    pub fn plain(c: char) -> Self {
        Self {
            base: c.to_ascii_lowercase(),
            mark: Mark::None,
            upper: c.is_ascii_uppercase(),
            from_w: false,
        }
    }

    pub fn u_horn_from_w(c: char) -> Self {
        Self {
            base: 'u',
            mark: Mark::Horn,
            upper: c.is_ascii_uppercase(),
            from_w: true,
        }
    }

    pub fn is_vowel(self) -> bool {
        matches!(self.base, 'a' | 'e' | 'i' | 'o' | 'u' | 'y')
    }

    /// Lowercase letter with its mark but no tone.
    pub fn marked(self) -> char {
        match (self.base, self.mark) {
            ('a', Mark::Circumflex) => 'â',
            ('a', Mark::Breve) => 'ă',
            ('e', Mark::Circumflex) => 'ê',
            ('o', Mark::Circumflex) => 'ô',
            ('o', Mark::Horn) => 'ơ',
            ('u', Mark::Horn) => 'ư',
            ('d', Mark::Stroke) => 'đ',
            (base, _) => base,
        }
    }

    pub fn render(self, tone: Tone) -> char {
        let lower = with_tone(self.marked(), tone);
        if self.upper {
            // Every letter used here has a single-character uppercase form.
            lower.to_uppercase().next().unwrap_or(lower)
        } else {
            lower
        }
    }
}

/// Order matches the `Tone` variants.
fn with_tone(c: char, tone: Tone) -> char {
    let row = match c {
        'a' => ['a', 'à', 'á', 'ả', 'ã', 'ạ'],
        'ă' => ['ă', 'ằ', 'ắ', 'ẳ', 'ẵ', 'ặ'],
        'â' => ['â', 'ầ', 'ấ', 'ẩ', 'ẫ', 'ậ'],
        'e' => ['e', 'è', 'é', 'ẻ', 'ẽ', 'ẹ'],
        'ê' => ['ê', 'ề', 'ế', 'ể', 'ễ', 'ệ'],
        'i' => ['i', 'ì', 'í', 'ỉ', 'ĩ', 'ị'],
        'o' => ['o', 'ò', 'ó', 'ỏ', 'õ', 'ọ'],
        'ô' => ['ô', 'ồ', 'ố', 'ổ', 'ỗ', 'ộ'],
        'ơ' => ['ơ', 'ờ', 'ớ', 'ở', 'ỡ', 'ợ'],
        'u' => ['u', 'ù', 'ú', 'ủ', 'ũ', 'ụ'],
        'ư' => ['ư', 'ừ', 'ứ', 'ử', 'ữ', 'ự'],
        'y' => ['y', 'ỳ', 'ý', 'ỷ', 'ỹ', 'ỵ'],
        _ => return c,
    };
    row[tone as usize]
}
