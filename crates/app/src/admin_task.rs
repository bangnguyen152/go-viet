//! "Start with Windows as administrator", through Task Scheduler.
//!
//! A task that runs elevated without asking must not point at a file that
//! ordinary programs can overwrite, or any of them could become administrator.
//! So the executable is first copied to Program Files. Both that and creating
//! the task happen in a short-lived elevated copy of this program (one UAC
//! prompt), which takes system paths from Windows, not from the environment.

use std::fs;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

use windows_sys::Win32::Foundation::{CloseHandle, HWND, WAIT_OBJECT_0};
use windows_sys::Win32::System::SystemInformation::GetSystemDirectoryW;
use windows_sys::Win32::System::Threading::{
    CREATE_NO_WINDOW, GetExitCodeProcess, WaitForSingleObject,
};
use windows_sys::Win32::UI::Shell::{
    FOLDERID_ProgramFiles, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW,
};

use crate::RESTART_FLAG;
use crate::win::{from_wide, known_folder, wide};

pub const INSTALL_FLAG: &str = "--install-admin-task";
pub const REMOVE_FLAG: &str = "--remove-admin-task";

const TASK: &str = "GoViet";
const HELPER_TIMEOUT_MS: u32 = 60_000;

/// Asking Task Scheduler starts a process, so the answer is remembered.
static ENABLED: AtomicBool = AtomicBool::new(false);

pub fn is_enabled() -> bool {
    ENABLED.load(Relaxed)
}

pub fn refresh() {
    ENABLED.store(schtasks(&["/Query", "/TN", TASK]), Relaxed);
}

/// Starts the installed copy now. Needs an elevated caller.
pub fn start() -> bool {
    schtasks(&["/Run", "/TN", TASK])
}

/// Runs the elevated helper. On success after enabling, the task has already
/// started the installed copy, which waits for this instance to exit.
pub fn set_enabled(window: HWND, enabled: bool) -> bool {
    let flag = if enabled { INSTALL_FLAG } else { REMOVE_FLAG };
    let ok = run_elevated(window, &format!("{flag} \"{}\"", current_user()));
    refresh();
    ok
}

/// Entry point of the elevated helper. Returns the process exit code.
pub fn run_helper(flag: &str, user: &str) -> i32 {
    // With another account's password at the UAC prompt, the task would be
    // created for that account instead of the person who asked.
    if !user.eq_ignore_ascii_case(&current_user()) {
        return 2;
    }
    let ok = match flag {
        INSTALL_FLAG => install(user).is_some(),
        _ => remove(),
    };
    i32::from(!ok)
}

fn install(user: &str) -> Option<()> {
    let directory = install_directory()?;
    let target = directory.join("go-viet.exe");
    let source = std::env::current_exe().ok()?;
    fs::create_dir_all(&directory).ok()?;
    if !is_same_file(&source, &target) {
        fs::copy(&source, &target).ok()?;
    }

    // Written next to the executable: a temp folder could be tampered with.
    let definition = directory.join("task.xml");
    let xml = task_xml(user, target.to_str()?);
    let bytes: Vec<u8> = "\u{FEFF}"
        .encode_utf16()
        .chain(xml.encode_utf16())
        .flat_map(u16::to_le_bytes)
        .collect();
    fs::write(&definition, bytes).ok()?;
    let created = schtasks(&["/Create", "/F", "/TN", TASK, "/XML", definition.to_str()?]);
    let _ = fs::remove_file(&definition);
    (created && start()).then_some(())
}

fn remove() -> bool {
    let removed = schtasks(&["/Delete", "/F", "/TN", TASK]);
    // Fails harmlessly while the installed copy is the one running.
    if let Some(directory) = install_directory() {
        let _ = fs::remove_file(directory.join("go-viet.exe"));
        let _ = fs::remove_dir(directory);
    }
    removed
}

fn is_same_file(a: &Path, b: &Path) -> bool {
    matches!((a.canonicalize(), b.canonicalize()), (Ok(a), Ok(b)) if a == b)
}

fn current_user() -> String {
    let var = |name| std::env::var(name).unwrap_or_default();
    format!("{}\\{}", var("USERDOMAIN"), var("USERNAME"))
}

fn install_directory() -> Option<PathBuf> {
    Some(known_folder(&FOLDERID_ProgramFiles)?.join("Go Viet"))
}

fn schtasks(args: &[&str]) -> bool {
    let mut directory = [0u16; 260];
    let len = unsafe { GetSystemDirectoryW(directory.as_mut_ptr(), directory.len() as u32) };
    if len == 0 || len as usize >= directory.len() {
        return false;
    }
    Command::new(Path::new(&from_wide(&directory)).join("schtasks.exe"))
        .args(args)
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

pub fn run_elevated(window: HWND, arguments: &str) -> bool {
    let Ok(path) = std::env::current_exe() else {
        return false;
    };
    let (verb, path, arguments) = (
        wide("runas"),
        wide(&path.to_string_lossy()),
        wide(arguments),
    );
    unsafe {
        let mut info: SHELLEXECUTEINFOW = std::mem::zeroed();
        info.cbSize = size_of::<SHELLEXECUTEINFOW>() as u32;
        info.fMask = SEE_MASK_NOCLOSEPROCESS;
        info.hwnd = window;
        info.lpVerb = verb.as_ptr();
        info.lpFile = path.as_ptr();
        info.lpParameters = arguments.as_ptr();
        if ShellExecuteExW(&mut info) == 0 || info.hProcess.is_null() {
            return false; // Usually: the user declined the UAC prompt.
        }
        let mut code = 1;
        let finished = WaitForSingleObject(info.hProcess, HELPER_TIMEOUT_MS) == WAIT_OBJECT_0
            && GetExitCodeProcess(info.hProcess, &mut code) != 0;
        CloseHandle(info.hProcess);
        finished && code == 0
    }
}

/// XML because the plain command line cannot lift the default limits: stop
/// after 72 hours, do not start on battery.
fn task_xml(user: &str, program: &str) -> String {
    let (user, program) = (escape(user), escape(program));
    format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <Triggers>
    <LogonTrigger><Enabled>true</Enabled><UserId>{user}</UserId></LogonTrigger>
  </Triggers>
  <Principals>
    <Principal id="Author">
      <UserId>{user}</UserId>
      <LogonType>InteractiveToken</LogonType>
      <RunLevel>HighestAvailable</RunLevel>
    </Principal>
  </Principals>
  <Settings>
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>
    <Priority>4</Priority>
  </Settings>
  <Actions Context="Author">
    <Exec><Command>"{program}"</Command><Arguments>{RESTART_FLAG}</Arguments></Exec>
  </Actions>
</Task>
"#
    )
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

#[cfg(test)]
mod tests {
    use super::task_xml;

    #[test]
    fn xml_escapes_names() {
        let xml = task_xml("PC\\A & <B>", "C:\\Program Files\\Go Viet\\go-viet.exe");
        assert!(xml.contains("<UserId>PC\\A &amp; &lt;B&gt;</UserId>"));
        assert!(xml.contains("<Command>\"C:\\Program Files\\Go Viet\\go-viet.exe\"</Command>"));
    }
}
