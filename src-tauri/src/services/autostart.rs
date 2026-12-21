//! Starting Pane when the user signs in. A build that is not for development turns it on the
//! first time it runs; after that the choice is the user's and Pane does not turn it back on.
//!
//! It is a scheduled task and not an entry of the `Run` key: Windows starts those a while after
//! the desktop appears, one after another, and measured here that put Pane about 27 seconds
//! behind the sign-in. A logon task starts right away.

use std::fmt::Display;
use std::fs;
use std::io;
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::Command;

use tauri::{AppHandle, Manager};
use windows::Win32::System::Threading::CREATE_NO_WINDOW;

const TASK_NAME: &str = "Pane";
const OFFERED_FILE_NAME: &str = "autostart-offered";

pub fn enable_on_first_run(app: &AppHandle) {
    // A development build would register the debug executable.
    if cfg!(debug_assertions) {
        return;
    }
    match app.path().app_local_data_dir() {
        Ok(dir) => enable_once(&dir, create_task),
        Err(error) => {
            eprintln!("autostart cannot be offered, the app data folder is unknown: {error}")
        }
    }
}

// The marker is written only after enabling worked, so a failure is tried again on the next run.
fn enable_once<E: Display>(dir: &Path, enable: impl FnOnce() -> Result<(), E>) {
    let marker = dir.join(OFFERED_FILE_NAME);
    if marker.exists() {
        return;
    }
    if let Err(error) = enable() {
        eprintln!("autostart could not be turned on: {error}");
        return;
    }
    if let Err(error) = fs::create_dir_all(dir).and_then(|()| fs::write(&marker, [])) {
        eprintln!("autostart was turned on but not recorded: {error}");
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

    fn scratch(name: &str) -> std::path::PathBuf {
        let dir =
            std::env::temp_dir().join(format!("pane-autostart-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn the_first_run_turns_it_on_and_records_it() {
        let dir = scratch("first");
        let calls = Cell::new(0);

        enable_once(&dir, || {
            calls.set(calls.get() + 1);
            Ok::<(), String>(())
        });

        assert_eq!(calls.get(), 1);
        assert!(dir.join(OFFERED_FILE_NAME).exists());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_later_run_leaves_the_users_choice_alone() {
        let dir = scratch("later");
        enable_once(&dir, || Ok::<(), String>(()));
        let calls = Cell::new(0);

        enable_once(&dir, || {
            calls.set(calls.get() + 1);
            Ok::<(), String>(())
        });

        assert_eq!(calls.get(), 0);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_failure_is_tried_again_on_the_next_run() {
        let dir = scratch("failed");

        enable_once(&dir, || Err("denied"));

        assert!(!dir.join(OFFERED_FILE_NAME).exists());
        let _ = fs::remove_dir_all(&dir);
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
