//! User settings, stored as JSON in %APPDATA%\Go Viet.

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use go_viet_engine::{InputMethod, Options, Shortcuts, ToneStyle};
use serde::{Deserialize, Serialize};
use windows_sys::Win32::UI::Shell::FOLDERID_RoamingAppData;

use crate::win::known_folder;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub simple_telex: bool,
    pub classic_tones: bool,
    pub shortcuts: BTreeMap<String, String>,
}

impl Settings {
    pub fn options(&self) -> Options {
        Options {
            method: if self.simple_telex {
                InputMethod::SimpleTelex
            } else {
                InputMethod::Telex
            },
            tone_style: if self.classic_tones {
                ToneStyle::Classic
            } else {
                ToneStyle::Modern
            },
        }
    }

    pub fn engine_shortcuts(&self) -> Shortcuts {
        Shortcuts::new(self.shortcuts.iter().map(|(k, t)| (k.as_str(), t.as_str())))
    }

    /// Returns false if either part is not acceptable.
    pub fn add_shortcut(&mut self, key: &str, text: &str) -> bool {
        let entry = Shortcuts::normalize_key(key).zip(Shortcuts::normalize_text(text));
        entry
            .map(|(key, text)| self.shortcuts.insert(key, text))
            .is_some()
    }

    /// Reads "key:text" lines, the format of UniKey and EVKey macro files.
    /// Returns how many lines were added and how many were skipped.
    pub fn import(&mut self, content: &str) -> (usize, usize) {
        let (mut added, mut skipped) = (0, 0);
        for line in content.trim_start_matches('\u{FEFF}').lines() {
            if line.trim().is_empty() || line.starts_with(';') {
                continue;
            }
            match line.split_once(':') {
                Some((key, text)) if self.add_shortcut(key, text) => added += 1,
                _ => skipped += 1,
            }
        }
        (added, skipped)
    }

    pub fn export(&self) -> String {
        let mut content = String::from("\u{FEFF};DO NOT DELETE THIS LINE*** version=1 ***\r\n");
        for (key, text) in &self.shortcuts {
            content.push_str(&format!("{key}:{text}\r\n"));
        }
        content
    }
}

fn path() -> Option<PathBuf> {
    Some(
        known_folder(&FOLDERID_RoamingAppData)?
            .join("Go Viet")
            .join("settings.json"),
    )
}

pub fn load() -> Settings {
    path().map(|path| load_from(&path)).unwrap_or_default()
}

pub fn save(settings: &Settings) -> io::Result<()> {
    save_to(&path().ok_or(io::ErrorKind::NotFound)?, settings)
}

fn load_from(path: &Path) -> Settings {
    let Ok(content) = fs::read(path) else {
        return Settings::default();
    };
    serde_json::from_slice(&content).unwrap_or_else(|_| {
        // Keep the unreadable file so that shortcuts can be rescued by hand.
        let _ = fs::rename(path, path.with_extension("bad.json"));
        Settings::default()
    })
}

/// Writes a new file and swaps it in, so a crash never leaves half a file.
fn save_to(path: &Path, settings: &Settings) -> io::Result<()> {
    if let Some(directory) = path.parent() {
        fs::create_dir_all(directory)?;
    }
    let temporary = path.with_extension("new.json");
    fs::write(&temporary, serde_json::to_vec_pretty(settings)?)?;
    fs::rename(&temporary, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_and_damaged_file() {
        let directory = std::env::temp_dir().join(format!("go-viet-test-{}", std::process::id()));
        let path = directory.join("settings.json");
        assert_eq!(load_from(&path), Settings::default());

        let mut settings = Settings {
            classic_tones: true,
            ..Settings::default()
        };
        assert!(settings.add_shortcut("VN", "Việt Nam"));
        save_to(&path, &settings).unwrap();
        save_to(&path, &settings).unwrap();
        assert_eq!(load_from(&path), settings);

        fs::write(&path, "{ not json").unwrap();
        assert_eq!(load_from(&path), Settings::default());
        assert!(path.with_extension("bad.json").exists());
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn import_and_export() {
        let mut settings = Settings::default();
        let file = "\u{FEFF};DO NOT DELETE THIS LINE*** version=1 ***\r\n\
            vn:Việt Nam\r\nweb:https://example.com\r\n\r\nkhông có dấu\r\na1:x\r\n";
        assert_eq!(settings.import(file), (2, 2));
        assert_eq!(settings.shortcuts["web"], "https://example.com");

        let mut copy = Settings::default();
        assert_eq!(copy.import(&settings.export()), (2, 0));
        assert_eq!(copy, settings);
    }
}
