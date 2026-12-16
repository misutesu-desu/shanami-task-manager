use super::*;
use windows::Win32::System::Services::*;
struct Handle(SC_HANDLE);
impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseServiceHandle(self.0);
        }
    }
}
#[derive(Debug)]
pub struct Service {
    pub name: String,
    pub display: String,
    pub pid: u32,
    pub state: u32,
    pub operations: &'static [Operation],
}
pub fn services() -> io::Result<Vec<Service>> {
    unsafe {
        let manager = Handle(
            OpenSCManagerW(None, None, SC_MANAGER_ENUMERATE_SERVICE).map_err(io::Error::other)?,
        );
        let mut data = vec![0u64; 32768];
        let mut resume = 0;
        let mut list = Vec::new();
        loop {
            let mut n = 0;
            let bytes = std::slice::from_raw_parts_mut(data.as_mut_ptr().cast(), data.len() * 8);
            let result = EnumServicesStatusExW(
                manager.0,
                SC_ENUM_PROCESS_INFO,
                SERVICE_WIN32,
                SERVICE_STATE_ALL,
                Some(bytes),
                &mut 0,
                &mut n,
                Some(&mut resume),
                None,
            );
            for item in std::slice::from_raw_parts(
                data.as_ptr().cast::<ENUM_SERVICE_STATUS_PROCESSW>(),
                n as usize,
            ) {
                list.push(Service {
                    name: item.lpServiceName.to_string().map_err(io::Error::other)?,
                    display: item.lpDisplayName.to_string().map_err(io::Error::other)?,
                    pid: item.ServiceStatusProcess.dwProcessId,
                    state: item.ServiceStatusProcess.dwCurrentState.0,
                    operations: operations(
                        item.ServiceStatusProcess.dwCurrentState,
                        item.ServiceStatusProcess.dwControlsAccepted,
                    ),
                });
            }
            match result {
                Ok(()) => break,
                Err(e) if e.code() == ERROR_MORE_DATA.to_hresult() && n > 0 => continue,
                Err(e) => return Err(io::Error::other(e)),
            }
        }
        list.sort_by_cached_key(|s| s.name.to_lowercase());
        Ok(list)
    }
}
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Operation {
    Start,
    Stop,
    Restart,
}
fn operations(state: SERVICE_STATUS_CURRENT_STATE, controls: u32) -> &'static [Operation] {
    match state {
        SERVICE_STOPPED => &[Operation::Start],
        SERVICE_RUNNING | SERVICE_PAUSED if controls & SERVICE_ACCEPT_STOP != 0 => {
            &[Operation::Stop, Operation::Restart]
        }
        _ => &[],
    }
}

#[test]
fn transitions_respect_accepted_controls() {
    assert_eq!(operations(SERVICE_STOPPED, 0), &[Operation::Start]);
    for state in [SERVICE_RUNNING, SERVICE_PAUSED] {
        assert!(operations(state, 0).is_empty());
        assert_eq!(
            operations(state, SERVICE_ACCEPT_STOP),
            &[Operation::Stop, Operation::Restart]
        );
    }
    for state in [
        SERVICE_START_PENDING,
        SERVICE_STOP_PENDING,
        SERVICE_CONTINUE_PENDING,
        SERVICE_PAUSE_PENDING,
    ] {
        assert!(operations(state, SERVICE_ACCEPT_STOP).is_empty());
    }
}
fn reached(status: &SERVICE_STATUS, target: SERVICE_STATUS_CURRENT_STATE) -> io::Result<bool> {
    if status.dwCurrentState == target {
        return Ok(true);
    }
    if target == SERVICE_RUNNING && status.dwCurrentState == SERVICE_STOPPED {
        let code = status.dwWin32ExitCode;
        return Err(if code == 0 {
            io::ErrorKind::UnexpectedEof.into()
        } else {
            io::Error::from_raw_os_error(code as i32)
        });
    }
    Ok(false)
}

fn wait_for(service: SC_HANDLE, target: SERVICE_STATUS_CURRENT_STATE) -> io::Result<()> {
    let start = Instant::now();
    let mut status = SERVICE_STATUS::default();
    loop {
        unsafe {
            QueryServiceStatus(service, &mut status).map_err(io::Error::other)?;
        }
        if reached(&status, target)? {
            return Ok(());
        }
        if start.elapsed().as_secs() >= 30 {
            return Err(io::ErrorKind::TimedOut.into());
        }
        std::thread::sleep(std::time::Duration::from_millis(150));
    }
}

pub fn change(name: &str, op: Operation) -> io::Result<()> {
    unsafe {
        let manager =
            Handle(OpenSCManagerW(None, None, SC_MANAGER_CONNECT).map_err(io::Error::other)?);
        let access = SERVICE_QUERY_STATUS
            | match op {
                Operation::Start => SERVICE_START,
                Operation::Stop => SERVICE_STOP,
                Operation::Restart => SERVICE_START | SERVICE_STOP,
            };
        let service = Handle(
            OpenServiceW(manager.0, PCWSTR(wide(name).as_ptr()), access)
                .map_err(|_| io::Error::last_os_error())?,
        );
        if op != Operation::Start {
            let mut status = SERVICE_STATUS::default();
            ControlService(service.0, SERVICE_CONTROL_STOP, &mut status)
                .map_err(io::Error::other)?;
            wait_for(service.0, SERVICE_STOPPED)?;
            if op == Operation::Stop {
                return Ok(());
            }
        }
        StartServiceW(service.0, None).map_err(io::Error::other)?;
        wait_for(service.0, SERVICE_RUNNING)
    }
}
#[test]
fn pending_requests_are_not_completed_transitions() {
    let mut status = SERVICE_STATUS::default();
    for (pending, target) in [
        (SERVICE_START_PENDING, SERVICE_RUNNING),
        (SERVICE_STOP_PENDING, SERVICE_STOPPED),
    ] {
        status.dwCurrentState = pending;
        assert!(!reached(&status, target).unwrap());
        status.dwCurrentState = target;
        assert!(reached(&status, target).unwrap());
    }
    status.dwCurrentState = SERVICE_STOPPED;
    assert!(reached(&status, SERVICE_RUNNING).is_err());
    status.dwWin32ExitCode = 1067;
    assert_eq!(
        reached(&status, SERVICE_RUNNING)
            .unwrap_err()
            .raw_os_error(),
        Some(1067)
    );
}
#[test]
fn enumerate() {
    let items = services().unwrap();
    assert!(!items.is_empty());
    assert!(items.iter().all(|s| !s.name.is_empty()));
    unsafe {
        let manager = Handle(OpenSCManagerW(None, None, SC_MANAGER_CONNECT).unwrap());
        let service = items
            .iter()
            .filter(|s| s.state == SERVICE_RUNNING.0)
            .find_map(|s| {
                OpenServiceW(
                    manager.0,
                    PCWSTR(wide(&s.name).as_ptr()),
                    SERVICE_QUERY_STATUS,
                )
                .ok()
                .map(Handle)
            })
            .unwrap();
        wait_for(service.0, SERVICE_RUNNING).unwrap();
    }
}
