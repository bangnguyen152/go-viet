//! Detects Ctrl + Shift pressed and released with nothing in between, so that
//! shortcuts such as Ctrl + Shift + T do not switch the language.

#[derive(Default)]
pub struct Hotkey {
    armed: bool,
}

impl Hotkey {
    /// Ctrl or Shift went down. `other_held`: the other one is already down.
    pub fn modifier_down(&mut self, repeat: bool, other_held: bool, alt_or_win: bool) {
        if !repeat {
            self.armed = other_held && !alt_or_win;
        }
    }

    /// Ctrl or Shift went up. Returns true when the language must switch.
    pub fn modifier_up(&mut self) -> bool {
        std::mem::take(&mut self.armed)
    }

    /// Any other key or a mouse button was used.
    pub fn disarm(&mut self) {
        self.armed = false;
    }
}

#[cfg(test)]
mod tests {
    use super::Hotkey;

    fn both_down() -> Hotkey {
        let mut hotkey = Hotkey::default();
        hotkey.modifier_down(false, false, false);
        hotkey.modifier_down(false, true, false);
        hotkey
    }

    #[test]
    fn fires_once_when_released() {
        let mut hotkey = both_down();
        assert!(hotkey.modifier_up());
        assert!(!hotkey.modifier_up());
    }

    #[test]
    fn auto_repeat_keeps_it_armed() {
        let mut hotkey = both_down();
        hotkey.modifier_down(true, true, false);
        assert!(hotkey.modifier_up());
    }

    #[test]
    fn single_modifier_does_nothing() {
        let mut hotkey = Hotkey::default();
        hotkey.modifier_down(false, false, false);
        assert!(!hotkey.modifier_up());
    }

    #[test]
    fn longer_shortcuts_do_nothing() {
        let mut hotkey = both_down();
        hotkey.disarm();
        hotkey.modifier_down(true, true, false);
        assert!(!hotkey.modifier_up());

        let mut hotkey = Hotkey::default();
        hotkey.modifier_down(false, true, true);
        assert!(!hotkey.modifier_up());
    }
}
