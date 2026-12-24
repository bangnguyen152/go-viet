use go_viet_engine::{Edit, Engine, Shortcuts};

fn type_text(keys: &str) -> String {
    let mut engine = Engine::default();
    engine.set_shortcuts(Shortcuts::new([
        ("vn", "Việt Nam"),
        ("dc", "được"),
        ("tks", "cảm ơn bạn"),
        ("ĐC", "địa chỉ"),
        ("vna", "vna"),
        ("x1", "never"),
        ("ls", "a\nb"),
    ]));
    let mut screen = String::new();
    for c in keys.chars() {
        let edit = if c == '<' {
            engine.backspace()
        } else {
            engine.type_char(c)
        };
        let mut apply = |backspaces: usize, text: &str| {
            (0..backspaces).for_each(|_| assert!(screen.pop().is_some()));
            screen.push_str(text);
        };
        let pass = match edit {
            Edit::PassThrough => true,
            Edit::Replace { backspaces, text } => {
                apply(backspaces, &text);
                false
            }
            Edit::ReplaceThenPass { backspaces, text } => {
                apply(backspaces, &text);
                true
            }
        };
        match (pass, c) {
            (true, '<') => drop(screen.pop()),
            (true, c) => screen.push(c),
            _ => {}
        }
    }
    screen
}

#[test]
fn shortcuts() {
    for (keys, expected) in [
        ("vn ", "Việt Nam "),
        ("vn", "vn"),
        ("toi o vn, dc.", "toi o Việt Nam, được."),
        ("vn\r", "Việt Nam\r"),
        ("(vn)", "(Việt Nam)"),
        ("VN Vn ", "VIỆT NAM Việt Nam "),
        ("Dc DC ", "Được ĐƯỢC "),
        ("tks ", "cảm ơn bạn "),
        ("ddc ", "địa chỉ "),
        // Part of something longer.
        ("a.vn ", "a.vn "),
        ("me@vn ", "me@vn "),
        ("1vn ", "1vn "),
        ("vn1 ", "vn1 "),
        ("vn/ ", "vn/ "),
        ("ab <vn ", "abvn "),
        ("vnx ", "vnx "),
        // Corrections before the word ends.
        ("vx<n ", "Việt Nam "),
        ("xx<<vn ", "Việt Nam "),
        // Invalid entries are ignored.
        ("ls ", "ls "),
        ("vna ", "vna "),
    ] {
        assert_eq!(type_text(keys), expected, "typed {keys:?}");
    }
}

#[test]
fn validation() {
    assert_eq!(Shortcuts::normalize_key(" VN "), Some("vn".into()));
    for bad in ["", " ", "a b", "a1", "a:", &"a".repeat(40)] {
        assert_eq!(Shortcuts::normalize_key(bad), None, "{bad:?}");
    }
    for bad in ["", "  ", "a\nb", "a\u{1b}b", &"a".repeat(501)] {
        assert_eq!(Shortcuts::normalize_text(bad), None, "{bad:?}");
    }
}
