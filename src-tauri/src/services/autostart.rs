//! Starting Pane when the user signs in, as `general.autostart` in `config.toml` says. The file
//! decides: if it asks for autostart and the task is not there, Pane makes it, and if it does
//! not ask, Pane removes it.
//!
//! It is a scheduled task and not an entry of the `Run` key: Windows starts those a while after
//! the desktop appears, one after another, and measured here that put Pane about 27 seconds
//! behind the sign-in. A logon task starts right away.

use std::fs;
use std::io;
use std::os::windows::process::CommandExt;
use std::process::Command;
use std::sync::{Mutex, PoisonError};
use std::thread;

use windows::Win32::System::Threading::CREATE_NO_WINDOW;

const TASK_NAME: &str = "Pane";

/// What the task was last made to be, so that a save that changes something else leaves it alone.
static APPLIED: Mutex<Option<bool>> = Mutex::new(None);

/// Makes the task match `enabled`. The first time it also writes the task again when it should
/// be there, so that it points to the Pane that is running. A development build would register
/// the debug executable, so it does nothing.
pub fn apply(enabled: bool) {
    if cfg!(debug_assertions) {
        return;
    }
    // Off the caller's thread: `schtasks` takes a moment, and the caller may be starting Pane.
    let spawned = thread::Builder::new()
        .name("autostart".into())
        .spawn(move || apply_with(&APPLIED, enabled, set_task));
    if let Err(error) = spawned {
        eprintln!("autostart could not be changed: {error}");
    }
}

// Holds the lock while it works, so two quick saves end with the last one.
fn apply_with(
    applied: &Mutex<Option<bool>>,
    enabled: bool,
    set: impl FnOnce(bool) -> io::Result<()>,
) {
    let mut applied = applied.lock().unwrap_or_else(PoisonError::into_inner);
    if *applied == Some(enabled) {
        return;
    }
    // Not recorded on failure, so the next save tries again.
    match set(enabled) {
        Ok(()) => *applied = Some(enabled),
        Err(error) => eprintln!("autostart could not be changed: {error}"),
    }
}

fn set_task(enabled: bool) -> io::Result<()> {
    if enabled {
        create_task()
    } else {
        delete_task()
    }
}

// A task for the signed-in user needs no administrator rights, but only the XML form of
// `schtasks` can say "this user only" and the other settings below.
fn create_task() -> io::Result<()> {
    let user = format!(
        "{}\\{}",
        std::env::var("USERDOMAIN").map_err(io::Error::other)?,
        std::env::var("USERNAME").map_err(io::Error::other)?
    );
    let exe = std::env::current_exe()?;
    let file = std::env::temp_dir().join(format!("pane-task-{}.xml", std::process::id()));
    fs::write(
        &file,
        utf16_with_bom(&task_xml(&user, &exe.to_string_lossy())),
    )?;

    let status = Command::new("schtasks")
        .args(["/Create", "/F", "/TN", TASK_NAME, "/XML"])
        .arg(&file)
        .creation_flags(CREATE_NO_WINDOW.0)
        .status();
    let _ = fs::remove_file(&file);

    match status?.code() {
        Some(0) => Ok(()),
        code => Err(io::Error::other(format!("schtasks ended with {code:?}"))),
    }
}

fn delete_task() -> io::Result<()> {
    if !task_exists()? {
        return Ok(());
    }
    let status = Command::new("schtasks")
        .args(["/Delete", "/F", "/TN", TASK_NAME])
        .creation_flags(CREATE_NO_WINDOW.0)
        .status()?;
    match status.code() {
        Some(0) => Ok(()),
        code => Err(io::Error::other(format!("schtasks ended with {code:?}"))),
    }
}

fn task_exists() -> io::Result<bool> {
    let output = Command::new("schtasks")
        .args(["/Query", "/TN", TASK_NAME])
        .creation_flags(CREATE_NO_WINDOW.0)
        .output()?;
    Ok(output.status.success())
}

fn utf16_with_bom(text: &str) -> Vec<u8> {
    let mut bytes = vec![0xFF, 0xFE];
    bytes.extend(text.encode_utf16().flat_map(u16::to_le_bytes));
    bytes
}

fn task_xml(user: &str, exe: &str) -> String {
    let user = escape(user);
    let exe = escape(exe);
    format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <Triggers>
    <LogonTrigger>
      <Enabled>true</Enabled>
      <UserId>{user}</UserId>
    </LogonTrigger>
  </Triggers>
  <Principals>
    <Principal id="Author">
      <UserId>{user}</UserId>
      <LogonType>InteractiveToken</LogonType>
      <RunLevel>LeastPrivilege</RunLevel>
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
    <Exec>
      <Command>{exe}</Command>
    </Exec>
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
    use std::cell::Cell;

    use super::*;

    #[test]
    fn the_first_save_sets_the_task() {
        let applied = Mutex::new(None);
        let calls = Cell::new(0);

        apply_with(&applied, true, |enabled| {
            assert!(enabled);
            calls.set(calls.get() + 1);
            Ok(())
        });

        assert_eq!(calls.get(), 1);
        assert_eq!(*applied.lock().unwrap(), Some(true));
    }

    #[test]
    fn a_save_that_leaves_it_as_it_was_does_not_touch_the_task() {
        let applied = Mutex::new(Some(true));
        let calls = Cell::new(0);

        apply_with(&applied, true, |_| {
            calls.set(calls.get() + 1);
            Ok(())
        });

        assert_eq!(calls.get(), 0);
    }

    #[test]
    fn turning_it_off_after_it_was_on_removes_the_task() {
        let applied = Mutex::new(Some(true));
        let calls = Cell::new(0);

        apply_with(&applied, false, |enabled| {
            assert!(!enabled);
            calls.set(calls.get() + 1);
            Ok(())
        });

        assert_eq!(calls.get(), 1);
        assert_eq!(*applied.lock().unwrap(), Some(false));
    }

    #[test]
    fn a_failure_is_tried_again_on_the_next_save() {
        let applied = Mutex::new(None);

        apply_with(&applied, true, |_| Err(io::Error::other("denied")));

        assert_eq!(*applied.lock().unwrap(), None);
    }

    #[test]
    fn the_task_runs_the_executable_for_that_user_only() {
        let xml = task_xml(r"PC\ana", r"C:\Apps\Pane\pane.exe");

        assert_eq!(xml.matches(r"<UserId>PC\ana</UserId>").count(), 2);
        assert!(xml.contains(r"<Command>C:\Apps\Pane\pane.exe</Command>"));
    }

    #[test]
    fn characters_of_xml_in_a_path_are_escaped() {
        let xml = task_xml("PC\\ana", r"C:\R&D <x>\pane.exe");

        assert!(xml.contains(r"<Command>C:\R&amp;D &lt;x&gt;\pane.exe</Command>"));
    }

    #[test]
    fn the_file_starts_with_a_utf16_byte_order_mark() {
        assert_eq!(utf16_with_bom("a"), [0xFF, 0xFE, b'a', 0]);
    }
}
