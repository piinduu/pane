//! Starting Pane when the user signs in, as `general.autostart` in `config.toml` says. The file
//! decides: if it asks for autostart and the task is not there, Pane makes it, and if it does
//! not ask, Pane removes it. A task that is there is left as it is, so what the user changed in
//! the Task Scheduler stays, and a copy of Pane run from another folder does not take it over.
//!
//! It is a scheduled task and not an entry of the `Run` key: Windows starts those a while after
//! the desktop appears, one after another, and measured here that put Pane about 27 seconds
//! behind the sign-in. A logon task starts right away.

use std::fs;
use std::io;
use std::os::windows::process::CommandExt;
use std::process::Command;
use std::sync::OnceLock;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;

use windows::Win32::System::Threading::CREATE_NO_WINDOW;

const TASK_NAME: &str = "Pane";

static WORKER: OnceLock<Option<Sender<bool>>> = OnceLock::new();

/// Makes the task match `enabled`. A development build would register the debug executable, so it
/// does nothing.
pub fn apply(enabled: bool) {
    if cfg!(debug_assertions) {
        return;
    }
    // On a thread of its own: `schtasks` takes a moment, and the caller may be starting Pane.
    let worker = WORKER.get_or_init(|| {
        let (sender, receiver) = mpsc::channel();
        thread::Builder::new()
            .name("autostart".into())
            .spawn(move || run(&receiver, set_task))
            .inspect_err(|error| log_error!("autostart could not be changed: {error}"))
            .ok()
            .map(|_| sender)
    });
    if let Some(sender) = worker {
        let _ = sender.send(enabled);
    }
}

/// Applies what it is told, in order. Saves that pile up while it works count as the last one.
fn run(requests: &Receiver<bool>, mut set: impl FnMut(bool) -> io::Result<()>) {
    let mut applied = None;
    while let Ok(mut enabled) = requests.recv() {
        while let Ok(next) = requests.try_recv() {
            enabled = next;
        }
        apply_with(&mut applied, enabled, &mut set);
    }
}

/// What the task was last made to be is in `applied`, so that a save that changes something else
/// leaves it alone.
fn apply_with(applied: &mut Option<bool>, enabled: bool, set: impl FnOnce(bool) -> io::Result<()>) {
    if *applied == Some(enabled) {
        return;
    }
    match set(enabled) {
        Ok(()) => *applied = Some(enabled),
        Err(error) => log_error!("autostart could not be changed: {error}"),
    }
}

fn set_task(enabled: bool) -> io::Result<()> {
    if enabled {
        if task_exists()? {
            Ok(())
        } else {
            create_task()
        }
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
    use std::cell::{Cell, RefCell};

    use super::*;

    #[test]
    fn the_first_save_sets_the_task() {
        let mut applied = None;
        let calls = Cell::new(0);

        apply_with(&mut applied, true, |enabled| {
            assert!(enabled);
            calls.set(calls.get() + 1);
            Ok(())
        });

        assert_eq!(calls.get(), 1);
        assert_eq!(applied, Some(true));
    }

    #[test]
    fn a_save_that_leaves_it_as_it_was_does_not_touch_the_task() {
        let mut applied = Some(true);
        let calls = Cell::new(0);

        apply_with(&mut applied, true, |_| {
            calls.set(calls.get() + 1);
            Ok(())
        });

        assert_eq!(calls.get(), 0);
    }

    #[test]
    fn turning_it_off_after_it_was_on_removes_the_task() {
        let mut applied = Some(true);
        let calls = Cell::new(0);

        apply_with(&mut applied, false, |enabled| {
            assert!(!enabled);
            calls.set(calls.get() + 1);
            Ok(())
        });

        assert_eq!(calls.get(), 1);
        assert_eq!(applied, Some(false));
    }

    #[test]
    fn a_failure_is_tried_again_on_the_next_save() {
        let mut applied = None;

        apply_with(&mut applied, true, |_| Err(io::Error::other("denied")));

        assert_eq!(applied, None);
    }

    #[test]
    fn saves_that_pile_up_count_as_the_last_one() {
        let (sender, receiver) = mpsc::channel();
        sender.send(true).unwrap();
        sender.send(false).unwrap();
        sender.send(true).unwrap();
        drop(sender);
        let calls = RefCell::new(Vec::new());

        run(&receiver, |enabled| {
            calls.borrow_mut().push(enabled);
            Ok(())
        });

        assert_eq!(*calls.borrow(), [true]);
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
