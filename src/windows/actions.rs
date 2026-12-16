use super::*;
use std::process::Command;
use windows::Win32::{
    Security::*,
    UI::Shell::{SHOP_FILEPATH, SHObjectProperties},
};

#[derive(Clone, Copy, Eq, PartialEq)]
pub enum Action {
    End,
    Restart,
    Location,
    Properties,
}

fn permitted(expected: Identity, actual: Option<Identity>, critical: Option<bool>) -> bool {
    expected.pid > 4
        && expected.pid != std::process::id()
        && expected.created_100ns != 0
        && actual == Some(expected)
        && critical == Some(false)
}
fn check(id: Identity, handle: HANDLE) -> io::Result<()> {
    let mut critical = BOOL(1);
    unsafe {
        IsProcessCritical(handle, &mut critical).map_err(io::Error::other)?;
    }
    if !permitted(id, Some(identity(handle)?), Some(critical.as_bool())) {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    Ok(())
}

fn same_user(handle: HANDLE) -> io::Result<bool> {
    fn token(proc: HANDLE) -> io::Result<(Vec<usize>, u32)> {
        unsafe {
            let mut h = HANDLE::default();
            OpenProcessToken(proc, TOKEN_QUERY, &mut h).map_err(io::Error::other)?;
            let h = Owned::new(h);
            let mut data = vec![0usize; 128];
            let mut len = 0;
            GetTokenInformation(
                *h,
                TokenUser,
                Some(data.as_mut_ptr().cast()),
                size_of_val(data.as_slice()) as u32,
                &mut len,
            )
            .map_err(io::Error::other)?;
            let mut elevation = TOKEN_ELEVATION::default();
            GetTokenInformation(
                *h,
                TokenElevation,
                Some((&raw mut elevation).cast()),
                size_of_val(&elevation) as u32,
                &mut len,
            )
            .map_err(io::Error::other)?;
            Ok((data, elevation.TokenIsElevated))
        }
    }
    unsafe {
        let (a, level) = token(handle)?;
        let (b, current) = token(GetCurrentProcess())?;
        Ok(current == level
            && EqualSid(
                (*a.as_ptr().cast::<TOKEN_USER>()).User.Sid,
                (*b.as_ptr().cast::<TOKEN_USER>()).User.Sid,
            )
            .is_ok())
    }
}
pub fn act(id: Identity, action: Action, confirm: impl FnOnce() -> bool) -> io::Result<bool> {
    let destructive = matches!(action, Action::End | Action::Restart);
    let access = if destructive {
        PROCESS_TERMINATE | PROCESS_SYNCHRONIZE
    } else {
        PROCESS_ACCESS_RIGHTS(0)
    };
    let h = open(id, access)?;
    if !destructive {
        let path = path_of(*h)?;
        if action == Action::Location {
            Command::new("explorer.exe")
                .arg(format!("/select,{path}"))
                .spawn()?;
        } else {
            unsafe {
                SHObjectProperties(None, SHOP_FILEPATH, PCWSTR(wide(&path).as_ptr()), None)
                    .ok()
                    .map_err(io::Error::other)?;
            }
        }
        return Ok(true);
    }
    check(id, *h)?;
    let restart = if action == Action::Restart {
        let mut apps: HashSet<u32> = HashSet::new();
        unsafe {
            EnumWindows(Some(visible_window), LPARAM((&raw mut apps) as isize))
                .map_err(io::Error::other)?;
        }
        let path = path_of(*h)?;
        if !apps.contains(&id.pid)
            || !same_user(*h)?
            || !path.to_lowercase().ends_with(".exe")
            || !std::path::Path::new(&path).is_file()
        {
            return Err(io::ErrorKind::Unsupported.into());
        }
        Some(path)
    } else {
        None
    };
    if !confirm() {
        return Ok(false);
    }
    // Keep the verified handle open across confirmation and recheck before termination.
    check(id, *h)?;
    unsafe {
        TerminateProcess(*h, 1).map_err(io::Error::other)?;
    }
    if let Some(path) = restart {
        if unsafe { WaitForSingleObject(*h, 5000) } != WAIT_OBJECT_0 {
            return Err(io::ErrorKind::TimedOut.into());
        }
        Command::new(path).spawn()?;
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::windows::{io::AsRawHandle, process::CommandExt};
    #[test]
    fn protected_and_unverified_targets_never_pass() {
        let id = Identity {
            pid: 42,
            created_100ns: 23,
        };
        for state in [Some(true), None] {
            assert!(!permitted(id, Some(id), state));
        }
        assert!(!permitted(id, None, Some(false)));
        assert!(!permitted(
            id,
            Some(Identity {
                created_100ns: 24,
                ..id
            }),
            Some(false)
        ));
        for pid in [0, 4, std::process::id()] {
            let p = Identity { pid, ..id };
            assert!(!permitted(p, Some(p), Some(false)));
        }
    }
    #[test]
    fn child_confirmation_cancel_exit_and_denied_rights() {
        let mut child = Command::new("ping.exe")
            .args(["-n", "30", "127.0.0.1"])
            .creation_flags(CREATE_NO_WINDOW.0)
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap();
        let id = identity(HANDLE(child.as_raw_handle())).unwrap();
        let restricted = open(id, PROCESS_ACCESS_RIGHTS(0)).unwrap();
        assert_eq!(
            unsafe { TerminateProcess(*restricted, 1) }
                .unwrap_err()
                .code(),
            windows::core::HRESULT::from_win32(ERROR_ACCESS_DENIED.0)
        );
        assert!(!act(id, Action::End, || false).unwrap());
        assert!(child.try_wait().unwrap().is_none());
        assert!(act(id, Action::End, || true).unwrap());
        child.wait().unwrap();
        assert!(act(id, Action::End, || panic!()).is_err());
    }
}
