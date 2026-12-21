//! What the Pane menu does with the session and the machine: lock, sleep, restart, shut down
//! and sign out.

use serde::Deserialize;
use ts_rs::TS;
use windows::Win32::Foundation::{CloseHandle, ERROR_NOT_ALL_ASSIGNED, GetLastError, HANDLE, LUID};
use windows::Win32::Security::{
    AdjustTokenPrivileges, LUID_AND_ATTRIBUTES, LookupPrivilegeValueW, SE_PRIVILEGE_ENABLED,
    SE_SHUTDOWN_NAME, TOKEN_ADJUST_PRIVILEGES, TOKEN_PRIVILEGES, TOKEN_QUERY,
};
use windows::Win32::System::Power::SetSuspendState;
use windows::Win32::System::Shutdown::{
    EWX_HYBRID_SHUTDOWN, EWX_LOGOFF, EWX_REBOOT, EWX_SHUTDOWN, EXIT_WINDOWS_FLAGS, ExitWindowsEx,
    LockWorkStation, SHTDN_REASON_FLAG_PLANNED,
};
use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
use windows::core::PCWSTR;

/// What Start does when fast startup is on, so that both ways of shutting down start the next
/// boot the same.
const SHUT_DOWN: EXIT_WINDOWS_FLAGS = EXIT_WINDOWS_FLAGS(EWX_SHUTDOWN.0 | EWX_HYBRID_SHUTDOWN.0);

/// A closed list, so that a page cannot ask for anything else.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum PowerAction {
    Lock,
    Sleep,
    Restart,
    ShutDown,
    SignOut,
}

impl PowerAction {
    /// Does it, and returns once Windows has taken the request; sleeping returns after waking.
    /// Nothing is forced: an app with unsaved work gets to say so, and Windows shows which apps
    /// are in the way.
    pub fn run(self) -> Result<(), String> {
        match self {
            Self::Lock => unsafe { LockWorkStation() }.map_err(|error| error.to_string()),
            Self::Sleep => {
                enable_shutdown_privilege()?;
                // Hibernate off, force off, wake events on.
                if unsafe { SetSuspendState(false, false, false) } {
                    Ok(())
                } else {
                    Err("the computer could not go to sleep".into())
                }
            }
            Self::SignOut => end_session(EWX_LOGOFF),
            Self::Restart => {
                enable_shutdown_privilege()?;
                end_session(EWX_REBOOT)
            }
            Self::ShutDown => {
                enable_shutdown_privilege()?;
                end_session(SHUT_DOWN)
            }
        }
    }
}

fn end_session(flags: EXIT_WINDOWS_FLAGS) -> Result<(), String> {
    unsafe { ExitWindowsEx(flags, SHTDN_REASON_FLAG_PLANNED) }.map_err(|error| error.to_string())
}

/// Windows gives every user the privilege to shut down, but a process starts with it switched
/// off.
fn enable_shutdown_privilege() -> Result<(), String> {
    let mut token = HANDLE::default();
    unsafe {
        OpenProcessToken(
            GetCurrentProcess(),
            TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY,
            &mut token,
        )
    }
    .map_err(|error| error.to_string())?;
    let result = enable_privilege(token);
    let _ = unsafe { CloseHandle(token) };
    result
}

fn enable_privilege(token: HANDLE) -> Result<(), String> {
    let mut luid = LUID::default();
    unsafe { LookupPrivilegeValueW(PCWSTR::null(), SE_SHUTDOWN_NAME, &mut luid) }
        .map_err(|error| error.to_string())?;
    let privileges = TOKEN_PRIVILEGES {
        PrivilegeCount: 1,
        Privileges: [LUID_AND_ATTRIBUTES {
            Luid: luid,
            Attributes: SE_PRIVILEGE_ENABLED,
        }],
    };
    unsafe { AdjustTokenPrivileges(token, false, Some(&privileges), 0, None, None) }
        .map_err(|error| error.to_string())?;
    // The call succeeds even when the token does not hold the privilege; this tells them apart.
    if unsafe { GetLastError() } == ERROR_NOT_ALL_ASSIGNED {
        return Err("this user may not shut the computer down".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use windows::Win32::System::Shutdown::{EWX_FORCE, EWX_FORCEIFHUNG};

    use super::*;

    #[test]
    fn no_way_of_ending_the_session_forces_the_apps() {
        for flags in [EWX_LOGOFF, EWX_REBOOT, SHUT_DOWN] {
            // Either would close an app with unsaved work.
            assert_eq!(flags.0 & (EWX_FORCE.0 | EWX_FORCEIFHUNG.0), 0);
        }
    }

    #[test]
    fn shutting_down_is_the_hybrid_shutdown_of_start() {
        assert_ne!(SHUT_DOWN.0 & EWX_SHUTDOWN.0, 0);
        assert_ne!(SHUT_DOWN.0 & EWX_HYBRID_SHUTDOWN.0, 0);
    }

    #[test]
    fn the_page_names_the_actions_in_camel_case() {
        let parsed: Vec<PowerAction> =
            serde_json::from_str(r#"["lock","sleep","restart","shutDown","signOut"]"#)
                .expect("names the page sends");
        assert_eq!(
            parsed,
            [
                PowerAction::Lock,
                PowerAction::Sleep,
                PowerAction::Restart,
                PowerAction::ShutDown,
                PowerAction::SignOut,
            ]
        );
    }
}
