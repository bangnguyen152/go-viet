//! State shared between the tray thread and the hook thread.

use std::io;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, Ordering::SeqCst};
use std::sync::{Mutex, MutexGuard, PoisonError};

use windows_sys::Win32::Foundation::HWND;

use crate::settings::{self, Settings};

static ENABLED: AtomicBool = AtomicBool::new(true);
static SETTINGS: Mutex<Option<Settings>> = Mutex::new(None);
/// Bumped on every change, so the hook can check cheaply on each key.
static VERSION: AtomicU32 = AtomicU32::new(0);
/// Window in which shortcuts must not expand, or zero.
static PAUSED_IN: AtomicIsize = AtomicIsize::new(0);

pub fn enabled() -> bool {
    ENABLED.load(SeqCst)
}

pub fn toggle_enabled() {
    ENABLED.fetch_xor(true, SeqCst);
}

pub fn version() -> u32 {
    VERSION.load(SeqCst)
}

fn lock() -> MutexGuard<'static, Option<Settings>> {
    SETTINGS.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn settings() -> Settings {
    lock().clone().unwrap_or_default()
}

/// Reads the file again, e.g. after the settings window changed it.
pub fn reload() {
    let settings = settings::load();
    *lock() = Some(settings);
    VERSION.fetch_add(1, SeqCst);
}

/// Applies a change on top of what is on disk, then saves it.
pub fn update(change: impl FnOnce(&mut Settings)) -> io::Result<()> {
    let mut settings = settings::load();
    change(&mut settings);
    let result = settings::save(&settings);
    *lock() = Some(settings);
    VERSION.fetch_add(1, SeqCst);
    result
}

pub fn pause_shortcuts(window: isize) {
    PAUSED_IN.store(window, SeqCst);
}

pub fn shortcuts_paused_in(window: HWND) -> bool {
    let paused = PAUSED_IN.load(SeqCst);
    paused != 0 && paused == window as isize
}
