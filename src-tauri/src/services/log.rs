//! What went wrong, written to `pane.log` because a release build has no console. It also says when
//! Pane starts and exits: a start with no exit before it means the last run was cut short.

use std::fmt::{Arguments, Display};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock, PoisonError};

use windows::Win32::System::SystemInformation::GetLocalTime;

const FILE_NAME: &str = "pane.log";
const OLD_FILE_NAME: &str = "pane.old.log";
const MAX_BYTES: u64 = 512 * 1024;

static LOG: OnceLock<Mutex<Log>> = OnceLock::new();

macro_rules! log_error {
    ($($message:tt)*) => {
        $crate::services::log::error(::std::format_args!($($message)*))
    };
}

/// Opens the file in `dir`. A development build has a console, and would mix its lines with those
/// of the installed Pane, so it does nothing.
pub fn start(dir: &Path) {
    if cfg!(debug_assertions) {
        return;
    }
    match Log::open(dir, MAX_BYTES) {
        Ok(log) => {
            let _ = LOG.set(Mutex::new(log));
            info(format_args!("Pane {} started", env!("CARGO_PKG_VERSION")));
        }
        Err(error) => log_error!("the log could not be opened: {error}"),
    }
}

pub fn info(message: Arguments) {
    write("INFO", &message);
}

pub fn error(message: Arguments) {
    write("ERROR", &message);
    // Not `eprintln!`, which panics when whoever reads stderr is gone.
    let _ = writeln!(io::stderr(), "{message}");
}

/// For the panic hook: the default one has already printed it.
pub fn panic(message: &dyn Display) {
    write("PANIC", message);
}

fn write(level: &str, message: &dyn Display) {
    let Some(log) = LOG.get() else {
        return;
    };
    // Formatted before taking the lock: a message that panics would come back here through the
    // panic hook and wait for itself.
    let line = format!("{} {level} {message}\n", now());
    let _ = log
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .append(&line);
}

fn now() -> String {
    let time = unsafe { GetLocalTime() };
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02}.{:03}",
        time.wYear,
        time.wMonth,
        time.wDay,
        time.wHour,
        time.wMinute,
        time.wSecond,
        time.wMilliseconds
    )
}

/// A file that starts over when it is full, keeping the one before it.
struct Log {
    dir: PathBuf,
    file: File,
    max: u64,
}

impl Log {
    fn open(dir: &Path, max: u64) -> io::Result<Self> {
        fs::create_dir_all(dir)?;
        let file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(dir.join(FILE_NAME))?;
        Ok(Self {
            dir: dir.to_path_buf(),
            file,
            max,
        })
    }

    fn append(&mut self, line: &str) -> io::Result<()> {
        let size = self.file.metadata()?.len();
        if size > 0 && size + line.len() as u64 > self.max {
            self.start_over()?;
        }
        self.file.write_all(line.as_bytes())
    }

    // Copied and emptied, not renamed: a file that cannot be kept (the old one open in an editor)
    // still does not grow without end. A second handle, because Windows does not let one in append
    // mode empty the file.
    fn start_over(&self) -> io::Result<()> {
        let _ = fs::copy(self.dir.join(FILE_NAME), self.dir.join(OLD_FILE_NAME));
        File::create(self.dir.join(FILE_NAME)).map(drop)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("pane-log-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            Self(dir)
        }

        fn read(&self, file: &str) -> String {
            fs::read_to_string(self.0.join(file)).unwrap()
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn a_new_run_adds_to_the_lines_of_the_last_one() {
        let folder = Folder::new("append");

        Log::open(&folder.0, 100).unwrap().append("one\n").unwrap();
        Log::open(&folder.0, 100).unwrap().append("two\n").unwrap();

        assert_eq!(folder.read(FILE_NAME), "one\ntwo\n");
    }

    #[test]
    fn a_full_file_starts_over_and_keeps_the_one_before() {
        let folder = Folder::new("full");
        let mut log = Log::open(&folder.0, 8).unwrap();

        for line in ["one\n", "two\n", "three\n"] {
            log.append(line).unwrap();
        }

        assert_eq!(folder.read(OLD_FILE_NAME), "one\ntwo\n");
        assert_eq!(folder.read(FILE_NAME), "three\n");
    }

    #[test]
    fn what_the_last_run_wrote_counts_towards_the_size() {
        let folder = Folder::new("size");
        Log::open(&folder.0, 8)
            .unwrap()
            .append("one\ntwo\n")
            .unwrap();

        Log::open(&folder.0, 8).unwrap().append("three\n").unwrap();

        assert_eq!(folder.read(FILE_NAME), "three\n");
    }

    #[test]
    fn a_file_emptied_by_someone_else_goes_on_from_its_start() {
        let folder = Folder::new("cleared");
        let mut log = Log::open(&folder.0, 100).unwrap();

        log.append("one\n").unwrap();
        fs::write(folder.0.join(FILE_NAME), "").unwrap();
        log.append("two\n").unwrap();

        assert_eq!(folder.read(FILE_NAME), "two\n");
    }

    #[test]
    fn a_full_file_is_emptied_even_if_it_cannot_be_kept() {
        let folder = Folder::new("blocked");
        let mut log = Log::open(&folder.0, 4).unwrap();
        fs::create_dir(folder.0.join(OLD_FILE_NAME)).unwrap();

        log.append("one\n").unwrap();
        log.append("two\n").unwrap();

        assert_eq!(folder.read(FILE_NAME), "two\n");
    }
}
