//! Updating at the press of a button.
//!
//! A program that sees every keystroke must not install just anything. A small
//! signed description names the version and the SHA-256 of the program, and
//! nothing is written before both have been checked. The new program must also
//! start once before it replaces the old one, which stays until the new one
//! is up.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::thread::sleep;
use std::time::{Duration, Instant};

use minisign_verify::{PublicKey, Signature};
use serde::Deserialize;
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::Security::Cryptography::{BCRYPT_SHA256_ALG_HANDLE, BCryptHash};

use crate::messages::{TRAY_CLASS, WM_HAND_OVER, find, post};
use crate::{RESTART_FLAG, admin_task, download, process, tray};

pub const VERSION: &str = env!("APP_VERSION");
/// `--self-check <version>`: exit with 0 if this is that version.
pub const SELF_CHECK_FLAG: &str = "--self-check";
/// `--install-update <folder>`: the elevated half of an update.
pub const INSTALL_FLAG: &str = "--install-update";

const KEY: &str = env!("UPDATE_KEY");
const URL: &str = env!("UPDATE_URL");
const MAX_MANIFEST: usize = 64 * 1024;
const MAX_PROGRAM: usize = 32 * 1024 * 1024;
const SELF_CHECK_TIMEOUT: Duration = Duration::from_secs(15);
const START_TIMEOUT: Duration = Duration::from_secs(15);

const MANIFEST_FILE: &str = "update.json";
const SIGNATURE_FILE: &str = "update.json.minisig";
const PROGRAM_FILE: &str = "go-viet.exe";

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    /// This build has no release key.
    SwitchedOff,
    Offline,
    NothingPublished,
    /// Wrong signature, wrong hash, or unreadable. Never install.
    Untrusted,
    /// The new program did not run; the old one is still in place.
    DoesNotRun,
    /// Files could not be replaced, or the UAC prompt was declined.
    NotInstalled,
}

impl From<download::Error> for Error {
    fn from(error: download::Error) -> Self {
        match error {
            download::Error::NotFound => Self::NothingPublished,
            download::Error::TooLarge => Self::Untrusted,
            download::Error::Failed => Self::Offline,
        }
    }
}

impl From<io::Error> for Error {
    fn from(_: io::Error) -> Self {
        Self::NotInstalled
    }
}

#[derive(Debug, Deserialize)]
struct Manifest {
    version: String,
    sha256: String,
    notes: String,
}

/// A newer version whose description carries a valid signature.
#[derive(Debug)]
pub struct Offer {
    manifest: Manifest,
    raw: Vec<u8>,
    signature: Vec<u8>,
}

impl Offer {
    pub fn version(&self) -> &str {
        &self.manifest.version
    }

    pub fn notes(&self) -> &str {
        &self.manifest.notes
    }

    /// Accepts only a signed description of a version newer than `current`,
    /// so an old release with a known hole cannot be served as an update.
    fn verify(
        raw: Vec<u8>,
        signature: Vec<u8>,
        key: &str,
        current: &str,
    ) -> Result<Option<Self>, Error> {
        let key = PublicKey::from_base64(key).map_err(|_| Error::Untrusted)?;
        let text = std::str::from_utf8(&signature).map_err(|_| Error::Untrusted)?;
        let decoded = Signature::decode(text).map_err(|_| Error::Untrusted)?;
        key.verify(&raw, &decoded, false)
            .map_err(|_| Error::Untrusted)?;
        let manifest: Manifest = serde_json::from_slice(&raw).map_err(|_| Error::Untrusted)?;
        let offered = parse_version(&manifest.version).ok_or(Error::Untrusted)?;
        let newer = Some(offered) > parse_version(current);
        Ok(newer.then_some(Self {
            manifest,
            raw,
            signature,
        }))
    }

    fn check_program(&self, program: &[u8]) -> Result<(), Error> {
        if sha256(program).is_some_and(|hash| hash.eq_ignore_ascii_case(&self.manifest.sha256)) {
            Ok(())
        } else {
            Err(Error::Untrusted)
        }
    }
}

fn parse_version(text: &str) -> Option<[u32; 3]> {
    let mut parts = text.split('.').map(|part| {
        let digits = !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit());
        digits.then(|| part.parse().ok())?
    });
    let version = [parts.next()??, parts.next()??, parts.next()??];
    parts.next().is_none().then_some(version)
}

fn sha256(data: &[u8]) -> Option<String> {
    let mut hash = [0u8; 32];
    let status = unsafe {
        BCryptHash(
            BCRYPT_SHA256_ALG_HANDLE,
            std::ptr::null(),
            0,
            data.as_ptr(),
            u32::try_from(data.len()).ok()?,
            hash.as_mut_ptr(),
            hash.len() as u32,
        )
    };
    (status == 0).then(|| hash.iter().map(|byte| format!("{byte:02x}")).collect())
}

/// Asks the release page once. `None` means this version is the latest.
pub fn check() -> Result<Option<Offer>, Error> {
    if KEY.is_empty() {
        return Err(Error::SwitchedOff);
    }
    let latest = format!("{URL}/latest/download");
    let raw = download::get(&format!("{latest}/{MANIFEST_FILE}"), MAX_MANIFEST)?;
    let signature = download::get(&format!("{latest}/{SIGNATURE_FILE}"), MAX_MANIFEST)?;
    Offer::verify(raw, signature, KEY, VERSION)
}

/// Downloads, checks and installs an offered version, then restarts the tray
/// program. The caller restarts itself.
pub fn install(window: HWND, offer: &Offer) -> Result<(), Error> {
    let url = format!("{URL}/download/v{}/{PROGRAM_FILE}", offer.version());
    let program = download::get(&url, MAX_PROGRAM)?;
    offer.check_program(&program)?;

    let target = std::env::current_exe()?;
    if !can_write_beside(&target) {
        install_elevated(window, offer, &program)?;
        admin_task::refresh();
        if !admin_task::is_enabled() {
            restart_tray(&target, false)?;
        }
        return Ok(());
    }
    swap(&target, &program, offer.version())?;
    restart_or_roll_back(&target, false)
}

fn can_write_beside(target: &Path) -> bool {
    let probe = target.with_file_name("go-viet.probe");
    let writable = fs::write(&probe, b"").is_ok();
    let _ = fs::remove_file(probe);
    writable
}

/// Hands the files to an elevated copy, which checks everything again: this
/// folder can be changed by any program of the user in the meantime.
fn install_elevated(window: HWND, offer: &Offer, program: &[u8]) -> Result<(), Error> {
    let folder = std::env::temp_dir().join(format!("go-viet-update-{}", std::process::id()));
    fs::create_dir_all(&folder)?;
    let result = (|| {
        fs::write(folder.join(MANIFEST_FILE), &offer.raw)?;
        fs::write(folder.join(SIGNATURE_FILE), &offer.signature)?;
        fs::write(folder.join(PROGRAM_FILE), program)?;
        let arguments = format!("{INSTALL_FLAG} \"{}\"", folder.display());
        if admin_task::run_elevated(window, &arguments) {
            Ok(())
        } else {
            Err(Error::NotInstalled)
        }
    })();
    let _ = fs::remove_dir_all(folder);
    result
}

/// Entry point of the elevated half. Returns the process exit code.
pub fn run_helper(folder: &str) -> i32 {
    i32::from(install_from(Path::new(folder)).is_err())
}

fn install_from(folder: &Path) -> Result<(), Error> {
    // Read once, then use only what is in memory.
    let read = |name: &str, limit: usize| -> Result<Vec<u8>, Error> {
        let path = folder.join(name);
        if fs::metadata(&path)?.len() > limit as u64 {
            return Err(Error::Untrusted);
        }
        Ok(fs::read(path)?)
    };
    let manifest = read(MANIFEST_FILE, MAX_MANIFEST)?;
    let signature = read(SIGNATURE_FILE, MAX_MANIFEST)?;
    let program = read(PROGRAM_FILE, MAX_PROGRAM)?;
    let offer = Offer::verify(manifest, signature, KEY, VERSION)?.ok_or(Error::Untrusted)?;
    offer.check_program(&program)?;

    let target = std::env::current_exe()?;
    swap(&target, &program, offer.version())?;
    admin_task::refresh();
    if admin_task::is_enabled() {
        // Only an elevated program may start the elevated task.
        return restart_or_roll_back(&target, true);
    }
    Ok(())
}

fn new_path(target: &Path) -> PathBuf {
    target.with_file_name("go-viet.new.exe")
}

fn old_path(target: &Path) -> PathBuf {
    target.with_file_name("go-viet.old.exe")
}

/// Puts the new program in place and keeps the old one next to it. Windows
/// allows renaming a running program, but not overwriting it.
fn swap(target: &Path, program: &[u8], version: &str) -> Result<(), Error> {
    let (new, old) = (new_path(target), old_path(target));
    if old.exists() {
        fs::remove_file(&old)?;
    }
    fs::write(&new, program)?;
    if !runs(&new, version) {
        let _ = fs::remove_file(&new);
        return Err(Error::DoesNotRun);
    }
    fs::rename(target, &old)?;
    if let Err(error) = fs::rename(&new, target) {
        let _ = fs::rename(&old, target);
        return Err(error.into());
    }
    Ok(())
}

/// Starts the program once, to find out about missing libraries, antivirus
/// blocks and the like while the old one is still in place.
fn runs(program: &Path, version: &str) -> bool {
    let Ok(mut child) = Command::new(program)
        .args([SELF_CHECK_FLAG, version])
        .spawn()
    else {
        return false;
    };
    let deadline = Instant::now() + SELF_CHECK_TIMEOUT;
    while Instant::now() < deadline {
        match child.try_wait() {
            Ok(Some(status)) => return status.success(),
            Ok(None) => sleep(Duration::from_millis(50)),
            Err(_) => break,
        }
    }
    stop(&mut child);
    false
}

fn stop(child: &mut Child) {
    let _ = child.kill();
    let _ = child.wait();
}

fn restart_or_roll_back(target: &Path, through_task: bool) -> Result<(), Error> {
    if restart_tray(target, through_task).is_ok() {
        return Ok(());
    }
    // The new program is in the way of the old one: move it aside first.
    let new = new_path(target);
    fs::rename(target, &new)?;
    fs::rename(old_path(target), target)?;
    let _ = fs::remove_file(new);
    let _ = restart_tray(target, through_task);
    Err(Error::DoesNotRun)
}

/// Replaces the running tray program and waits until the new one answers.
fn restart_tray(target: &Path, through_task: bool) -> Result<(), Error> {
    let before = find(TRAY_CLASS).map(process::window_process);
    post(TRAY_CLASS, WM_HAND_OVER, 0, 0);
    let mut child = None;
    if through_task {
        if !admin_task::start() {
            return Err(Error::DoesNotRun);
        }
    } else {
        child = Some(Command::new(target).arg(RESTART_FLAG).spawn()?);
    }
    let deadline = Instant::now() + START_TIMEOUT;
    while Instant::now() < deadline {
        let now = find(TRAY_CLASS).map(process::window_process);
        if now.is_some() && now != before && tray::ask_vietnamese().is_some() {
            return Ok(());
        }
        sleep(Duration::from_millis(100));
    }
    if let Some(child) = &mut child {
        stop(child);
    }
    Err(Error::DoesNotRun)
}

/// Deletes what an earlier update left behind; files in use stay for next time.
pub fn clean_up() {
    if let Ok(target) = std::env::current_exe() {
        let _ = fs::remove_file(old_path(&target));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use minisign::{KeyAlgorithm, KeyPair};

    fn signed(keys: &KeyPair, manifest: &str) -> (Vec<u8>, Vec<u8>) {
        let signature = minisign::sign(None, &keys.sk, manifest.as_bytes(), None, None).unwrap();
        (manifest.into(), signature.into_string().into())
    }

    fn manifest(version: &str) -> String {
        let hash = sha256(b"program").unwrap();
        format!(r#"{{"version":"{version}","sha256":"{hash}","notes":"Sửa lỗi"}}"#)
    }

    #[test]
    fn signature_version_and_hash() {
        let keys = KeyPair::generate_unencrypted_keypair(KeyAlgorithm::Ed25519).unwrap();
        let other = KeyPair::generate_unencrypted_keypair(KeyAlgorithm::Ed25519).unwrap();
        let key = keys.pk.to_base64();
        let (raw, signature) = signed(&keys, &manifest("0.10.0"));
        let verify = |raw: &[u8], signature: &[u8], current| {
            Offer::verify(raw.to_vec(), signature.to_vec(), &key, current)
        };

        let offer = verify(&raw, &signature, "0.9.9").unwrap().unwrap();
        assert_eq!((offer.version(), offer.notes()), ("0.10.0", "Sửa lỗi"));
        assert_eq!(offer.check_program(b"program"), Ok(()));
        assert_eq!(offer.check_program(b"Program"), Err(Error::Untrusted));

        // The same or an older version is not an update.
        assert!(verify(&raw, &signature, "0.10.0").unwrap().is_none());
        assert!(verify(&raw, &signature, "1.0.0").unwrap().is_none());

        let changed = manifest("0.11.0");
        let (_, forged) = signed(&other, &manifest("0.10.0"));
        for (raw, signature) in [
            (changed.as_bytes(), &signature[..]),
            (&raw, &forged),
            (&raw, b""),
            (&raw, b"not a signature"),
        ] {
            assert_eq!(
                verify(raw, signature, "0.1.0").unwrap_err(),
                Error::Untrusted
            );
        }
    }

    #[test]
    fn versions() {
        assert!(parse_version("0.10.0") > parse_version("0.9.12"));
        for bad in [
            "", "1", "1.2", "1.2.3.4", "1.2.x", "1.2.+3", "1.2./3", "v1.2.3",
        ] {
            assert_eq!(parse_version(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn known_hash() {
        let expected = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        assert_eq!(sha256(b"abc").as_deref(), Some(expected));
    }
}
