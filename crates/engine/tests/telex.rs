use go_viet_engine::{Edit, Engine, InputMethod, Options, ToneStyle};

/// A text field that applies edits exactly as an application would.
struct Field {
    engine: Engine,
    text: String,
}

impl Field {
    fn new(options: Options) -> Self {
        Self {
            engine: Engine::new(options),
            text: String::new(),
        }
    }

    /// `<` stands for the Backspace key.
    fn key(&mut self, c: char) {
        let edit = if c == '<' {
            self.engine.backspace()
        } else {
            self.engine.type_char(c)
        };
        match edit {
            Edit::PassThrough if c == '<' => {
                self.text.pop();
            }
            Edit::PassThrough => self.text.push(c),
            Edit::ReplaceThenPass { .. } => unreachable!("no shortcuts defined"),
            Edit::Replace { backspaces, text } => {
                for _ in 0..backspaces {
                    assert!(self.text.pop().is_some(), "deleted past start of field");
                }
                self.text.push_str(&text);
            }
        }
    }
}

fn type_with(options: Options, keys: &str) -> String {
    let mut field = Field::new(options);
    keys.chars().for_each(|c| field.key(c));
    field.text
}

fn check(cases: &[(&str, &str)]) {
    check_with(Options::default(), cases);
}

fn check_with(options: Options, cases: &[(&str, &str)]) {
    for (keys, expected) in cases {
        assert_eq!(&type_with(options, keys), expected, "typed {keys:?}");
    }
}

#[test]
fn basic_marks_and_tones() {
    check(&[
        ("aa", "â"),
        ("aw", "ă"),
        ("ee", "ê"),
        ("oo", "ô"),
        ("ow", "ơ"),
        ("uw", "ư"),
        ("w", "ư"),
        ("dd", "đ"),
        ("as", "á"),
        ("af", "à"),
        ("ar", "ả"),
        ("ax", "ã"),
        ("aj", "ạ"),
        ("asz", "a"),
        ("asf", "à"),
        ("tieengs Vieetj", "tiếng Việt"),
        ("DDaats nuwowcs", "Đất nước"),
        ("TIEENGS VIEETJ", "TIẾNG VIỆT"),
    ]);
}

#[test]
fn keys_in_any_order() {
    check(&[
        ("tiengse", "tiếng"),
        ("tienges", "tiếng"),
        ("tieesng", "tiếng"),
        ("dangd", "đang"),
        ("dduongwf", "đường"),
        ("duongdwf", "đường"),
        ("nuocws", "nước"),
        ("tuansa", "tuấn"),
        ("muaw", "mưa"),
        ("luuw", "lưu"),
        ("hoacwj", "hoặc"),
        ("nguoiwf", "người"),
        ("ruouwj", "rượu"),
        ("cauas", "cấu"),
        ("duwongf", "dường"),
        ("hoanf", "hoàn"),
        ("hofan", "hoàn"),
    ]);
}

#[test]
fn qu_gi_and_uo() {
    check(&[
        ("quas", "quá"),
        ("quys", "quý"),
        ("quyeenr", "quyển"),
        ("quoocs", "quốc"),
        ("quow", "quơ"),
        ("quawng", "quăng"),
        ("gif", "gì"),
        ("giaf", "già"),
        ("gisa", "giá"),
        ("giuwx", "giữ"),
        ("gieengs", "giếng"),
        ("gins", "gín"),
        ("thuowr", "thuở"),
        ("thuowng", "thương"),
        ("huow", "huơ"),
        ("huowng", "hương"),
        ("uoow", "ươ"),
        ("uowo", "uô"),
    ]);
}

#[test]
fn tone_placement_styles() {
    let words = [
        "hoaf", "khoer", "thuys", "hoafn", "toans", "ngoafi", "khuyur", "muaf", "miaf",
    ];
    let modern = [
        "hoà", "khoẻ", "thuý", "hoàn", "toán", "ngoài", "khuỷu", "mùa", "mìa",
    ];
    let classic = [
        "hòa", "khỏe", "thúy", "hoàn", "toán", "ngoài", "khuỷu", "mùa", "mìa",
    ];
    for i in 0..words.len() {
        assert_eq!(type_with(Options::default(), words[i]), modern[i]);
        let options = Options {
            tone_style: ToneStyle::Classic,
            ..Options::default()
        };
        assert_eq!(type_with(options, words[i]), classic[i]);
    }
}

#[test]
fn repeating_a_key_cancels_it() {
    check(&[
        ("ass", "as"),
        ("asss", "ass"),
        ("aaa", "aa"),
        ("eee", "ee"),
        ("ddd", "dd"),
        ("aww", "aw"),
        ("uww", "uw"),
        ("ww", "w"),
        ("tww", "tw"),
        ("uoww", "uow"),
        ("tesst", "test"),
        ("xooong", "xoong"),
        ("sooocs", "soóc"),
    ]);
}

#[test]
fn simple_telex_keeps_lone_w() {
    let simple = Options {
        method: InputMethod::SimpleTelex,
        ..Options::default()
    };
    check_with(
        simple,
        &[
            ("w", "w"),
            ("www", "www"),
            ("tw", "tw"),
            ("uw", "ư"),
            ("tuwf", "từ"),
            ("nuwowcs", "nước"),
            ("awn", "ăn"),
            ("windows", "windows"),
        ],
    );
}

#[test]
fn words_that_cannot_be_vietnamese_are_left_alone() {
    check(&[
        ("class", "class"),
        ("print", "print"),
        ("string", "string"),
        ("fast", "fast"),
        ("http", "http"),
        ("ddc", "đc"),
        ("ddt", "đt"),
        ("hocf", "hocf"),
        ("s", "s"),
        ("z", "z"),
    ]);
}

#[test]
fn place_names() {
    check(&[("DDawks Lawks", "Đắk Lắk"), ("Kroong", "Krông")]);
}

#[test]
fn backspace() {
    check(&[
        ("toans<", "toá"),
        ("toans<<", "to"),
        ("toans<<<<", ""),
        ("gias<", "gi"),
        ("as<a", "a"),
        ("ass<s", "á"),
        ("a <s", "as"),
        ("vieetj<t", "việt"),
        ("dd<d", "d"),
        ("<", ""),
        ("tieengs<<<<<tooi", "tôi"),
    ]);
    // Classic style moves the tone when the coda goes away.
    let classic = Options {
        tone_style: ToneStyle::Classic,
        ..Options::default()
    };
    check_with(classic, &[("toans<", "tóa"), ("toans<n", "toán")]);
}

#[test]
fn ordinary_letters_pass_through() {
    let mut engine = Engine::default();
    for c in "nhanh ".chars() {
        assert_eq!(engine.type_char(c), Edit::PassThrough);
    }
    engine.type_char('a');
    assert_eq!(
        engine.type_char('s'),
        Edit::Replace {
            backspaces: 1,
            text: "á".into()
        }
    );
}

/// Converts Vietnamese text to Telex, independently of the engine.
fn to_telex(text: &str, marks_last: bool) -> String {
    const VOWELS: [(&str, &str); 12] = [
        ("aàáảãạ", "a"),
        ("ăằắẳẵặ", "aw"),
        ("âầấẩẫậ", "aa"),
        ("eèéẻẽẹ", "e"),
        ("êềếểễệ", "ee"),
        ("iìíỉĩị", "i"),
        ("oòóỏõọ", "o"),
        ("ôồốổỗộ", "oo"),
        ("ơờớởỡợ", "ow"),
        ("uùúủũụ", "u"),
        ("ưừứửữự", "uw"),
        ("yỳýỷỹỵ", "y"),
    ];
    let mut words = Vec::new();
    for word in text.split_whitespace() {
        let (mut keys, mut marks, mut tone) = (String::new(), String::new(), String::new());
        for c in word.chars() {
            let hit = VOWELS
                .iter()
                .find_map(|(row, keys)| row.chars().position(|v| v == c).map(|t| (*keys, t)));
            let (base, t) = match hit {
                Some(hit) => hit,
                None if c == 'đ' => ("dd", 0),
                None => {
                    keys.push(c);
                    continue;
                }
            };
            keys.push_str(&base[..1]);
            if marks_last {
                // One w is enough for ươ.
                if !(&base[1..] == "w" && marks.contains('w')) {
                    marks.push_str(&base[1..]);
                }
            } else {
                keys.push_str(&base[1..]);
            }
            if t > 0 {
                tone.push(['f', 's', 'r', 'x', 'j'][t - 1]);
            }
        }
        words.push(keys + &marks + &tone);
    }
    words.join(" ")
}

const SAMPLE: &str = "\
    một hai ba bốn năm sáu bảy tám chín mười hôm nay trời mưa rất to nên chúng tôi phải ở nhà \
    người việt nam thường uống nước chè vào buổi sáng và ăn phở với bánh quẩy \
    con đường nhỏ dẫn đến trường học nằm khuất sau những rặng tre xanh mướt \
    quyển sách này được viết bằng ngôn ngữ giản dị dễ hiểu nhưng rất sâu sắc \
    khuya rồi mà tiếng xe vẫn chạy ngoài ngõ nghe rõ từng tiếng một \
    giữ gìn sức khoẻ là điều quan trọng nhất đối với mọi người trong gia đình \
    hoà bình thuý kiều huỳnh nguyễn thuở xưa quốc gia nghiêng ngả khuỷu tay ngoằn ngoèo \
    hươu rượu bưu điện cứu trợ yêu thương yếu ớt tuyết rơi chuyện trò luật lệ khuếch đại \
    nguệch ngoạc loắt choắt xoáy nước hoạt động thoải mái quét dọn quýt ngọt giếng giặt giũ \
    kỹ thuật lý thuyết mỹ thuật tuần trước tuổi trẻ muỗi chuối đuổi cười lưỡi bưởi \
    đẹp đẽ kẽo kẹt kêu gọi nếu thêu dịu dàng bìa cửa múa lửa chừa thầy cấy dậy khuấy";

#[test]
fn round_trips_real_words() {
    for word in SAMPLE.split_whitespace() {
        for marks_last in [false, true] {
            let keys = to_telex(word, marks_last);
            // A final "thuở"-style word is the only case where w is ambiguous.
            assert_eq!(type_with(Options::default(), &keys), word, "typed {keys:?}");
        }
    }
}

/// Whatever is typed, the screen must match the engine's idea of the word.
#[test]
fn random_keys_never_desync() {
    let alphabet: Vec<char> = "aaeeoouuiywwddsfrxjzngthcqkpmASWD <<<".chars().collect();
    for method in [InputMethod::Telex, InputMethod::SimpleTelex] {
        for tone_style in [ToneStyle::Modern, ToneStyle::Classic] {
            let mut field = Field::new(Options { method, tone_style });
            let mut seed: u64 = 0x9E37_79B9_7F4A_7C15;
            for _ in 0..200_000 {
                seed ^= seed << 13;
                seed ^= seed >> 7;
                seed ^= seed << 17;
                let c = alphabet[(seed % alphabet.len() as u64) as usize];
                field.key(c);
                if field.text.is_empty() {
                    field.engine.reset();
                }
                let word = field.engine.word();
                assert!(field.text.ends_with(&word), "{:?} vs {word:?}", field.text);
                if field.text.len() > 4096 {
                    field.text.clear();
                    field.engine.reset();
                }
            }
        }
    }
}

#[test]
fn very_long_input_is_bounded() {
    let keys = "b".repeat(10_000);
    assert_eq!(type_with(Options::default(), &keys), keys);
}

/// Marks typed after the final consonant, before or after the tone key.
#[test]
fn marks_after_final_consonant() {
    check(&[
        ("diepej", "diệp"),
        ("diepje", "diệp"),
        ("dieejp", "diệp"),
        ("Diepej", "Diệp"),
        ("DIEPEJ", "DIỆP"),
        ("vietej", "việt"),
        ("duongdw", "đương"),
        ("hopoj", "hộp"),
        ("thichs", "thích"),
        ("capas", "cấp"),
        ("matwj", "mặt"),
        ("motoj", "một"),
        ("biets", "biét"),
        ("bietse", "biết"),
        ("diepeje", "diẹpe"),
    ]);
    let simple = Options {
        method: InputMethod::SimpleTelex,
        ..Options::default()
    };
    check_with(simple, &[("diepej", "diệp"), ("vietej", "việt")]);
}
