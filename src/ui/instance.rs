use super::*;
use std::time::Duration;

pub(super) struct Instance(Owned<HANDLE>);

impl Drop for Instance {
    fn drop(&mut self) {
        unsafe {
            let _ = ReleaseMutex(*self.0);
        }
    }
}

pub(super) fn acquire(
    name: PCWSTR,
    mut activate: impl FnMut() -> bool,
) -> Result<Option<Instance>> {
    let mutex = unsafe { Owned::new(CreateMutexW(None, false, name)?) };
    let start = Instant::now();
    let mut delay = 0;
    loop {
        // A surviving handle does not mean the previous UI thread is still running.
        match unsafe { WaitForSingleObject(*mutex, delay) } {
            WAIT_OBJECT_0 | WAIT_ABANDONED => return Ok(Some(Instance(mutex))),
            WAIT_TIMEOUT => (),
            _ => return Err(windows::core::Error::from_thread()),
        }
        if activate() {
            return Ok(None);
        }
        if start.elapsed() >= Duration::from_secs(5) {
            return Err(ERROR_TIMEOUT.to_hresult().into());
        }
        delay = 30;
    }
}

pub(super) fn activate() -> bool {
    unsafe {
        let Ok(h) = FindWindowW(CLASS, TITLE) else {
            return false;
        };
        let mut pid = 0;
        GetWindowThreadProcessId(h, Some(&mut pid));
        if pid == 0 {
            return false;
        }
        let _ = AllowSetForegroundWindow(pid);
        let mut handled = 0;
        let sent = SendMessageTimeoutW(
            h,
            SHOW,
            WPARAM(0),
            LPARAM(0),
            SMTO_ABORTIFHUNG | SMTO_ERRORONEXIT,
            500,
            Some(&mut handled),
        );
        sent.0 != 0 && handled == 1
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn concurrent_launches_forward_and_shutdown_releases_ownership() {
        let name = format!(r"Local\Shanami.Test.{}", std::process::id());
        let wide_name = wide(&name);
        let first = acquire(PCWSTR(wide_name.as_ptr()), || panic!())
            .unwrap()
            .unwrap();
        std::thread::scope(|scope| {
            for _ in 0..4 {
                scope.spawn(|| {
                    let mut calls = 0;
                    assert!(
                        acquire(PCWSTR(wide_name.as_ptr()), || {
                            calls += 1;
                            true
                        })
                        .unwrap()
                        .is_none()
                    );
                    assert_eq!(calls, 1);
                });
            }
        });
        let (tx, rx) = std::sync::mpsc::sync_channel(0);
        std::thread::scope(|scope| {
            scope.spawn(|| {
                let mut signaled = false;
                let next = acquire(PCWSTR(wide_name.as_ptr()), || {
                    if !signaled {
                        tx.send(()).unwrap();
                        signaled = true;
                    }
                    false
                })
                .unwrap();
                assert!(next.is_some());
            });
            rx.recv_timeout(Duration::from_secs(2)).unwrap();
            drop(first);
        });
    }
}
