use crate::{
    collect::CachedCollector,
    model::Identity,
    processes::{Group, Row},
    sampling::Demand,
};
use std::{
    collections::{HashMap, HashSet},
    io,
    time::Instant,
};
use windows::{
    Win32::{
        Foundation::*, Storage::FileSystem::*, System::Threading::*, UI::WindowsAndMessaging::*,
    },
    core::{BOOL, Owned, PCWSTR, PWSTR, w},
};

pub fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

pub fn identity(handle: HANDLE) -> io::Result<Identity> {
    let [mut start, mut exit, mut kernel, mut user] = [FILETIME::default(); 4];
    unsafe {
        GetProcessTimes(handle, &mut start, &mut exit, &mut kernel, &mut user)
            .map_err(io::Error::other)?;
        if exit.dwHighDateTime != 0 || exit.dwLowDateTime != 0 {
            return Err(io::ErrorKind::NotFound.into());
        }
        Ok(Identity {
            pid: GetProcessId(handle),
            created_100ns: (u64::from(start.dwHighDateTime) << 32) | u64::from(start.dwLowDateTime),
        })
    }
}
pub fn open(id: Identity, access: PROCESS_ACCESS_RIGHTS) -> io::Result<Owned<HANDLE>> {
    let handle = unsafe {
        Owned::new(
            OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | access, false, id.pid)
                .map_err(|_| io::Error::last_os_error())?,
        )
    };
    if identity(*handle)? != id {
        return Err(io::ErrorKind::NotFound.into());
    }
    Ok(handle)
}
pub fn path_of(handle: HANDLE) -> io::Result<String> {
    let mut buf = vec![0; 32768];
    let mut len = buf.len() as u32;
    unsafe {
        QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_WIN32,
            PWSTR(buf.as_mut_ptr()),
            &mut len,
        )
        .map_err(io::Error::other)?;
    }
    String::from_utf16(&buf[..len as usize]).map_err(io::Error::other)
}

fn publisher(path: &str) -> Option<String> {
    if path.is_empty() || path.starts_with(r"\\") {
        return None;
    }
    let name = wide(path);
    unsafe {
        let size = GetFileVersionInfoSizeW(PCWSTR(name.as_ptr()), None);
        if size == 0 || size > 4 * 1024 * 1024 {
            return None;
        }
        let mut data = vec![0u32; (size as usize).div_ceil(4)];
        GetFileVersionInfoW(PCWSTR(name.as_ptr()), None, size, data.as_mut_ptr().cast()).ok()?;
        let mut value = std::ptr::null_mut();
        let mut len = 0;
        if !VerQueryValueW(
            data.as_ptr().cast(),
            w!(r"\VarFileInfo\Translation"),
            &mut value,
            &mut len,
        )
        .as_bool()
            || len < 4
        {
            return None;
        }
        let lang = value.cast::<u16>().read_unaligned();
        let page = value.cast::<u16>().add(1).read_unaligned();
        let key = wide(&format!(
            r"\StringFileInfo\{lang:04x}{page:04x}\CompanyName"
        ));
        if !VerQueryValueW(
            data.as_ptr().cast(),
            PCWSTR(key.as_ptr()),
            &mut value,
            &mut len,
        )
        .as_bool()
            || len == 0
        {
            return None;
        }
        Some(
            String::from_utf16_lossy(std::slice::from_raw_parts(value.cast(), len as usize))
                .trim_end_matches('\0')
                .to_string(),
        )
    }
}

unsafe extern "system" fn visible_window(hwnd: HWND, param: LPARAM) -> BOOL {
    unsafe {
        if IsWindowVisible(hwnd).as_bool()
            && GetWindowTextLengthW(hwnd) > 0
            && GetWindowLongPtrW(hwnd, GWL_EXSTYLE) & WS_EX_TOOLWINDOW.0 as isize == 0
        {
            let mut pid = 0;
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
            (*(param.0 as *mut HashSet<u32>)).insert(pid);
        }
    }
    BOOL(1)
}

#[derive(Default)]
struct Meta {
    path: Option<String>,
    company: Option<String>,
    sample: Option<(Instant, u64)>,
}
#[derive(Default)]
pub struct ProcessSource {
    collector: CachedCollector,
    cache: HashMap<Identity, Meta>,
}
impl ProcessSource {
    pub fn read(&mut self, d: &Demand, cancel: &dyn Fn() -> bool) -> io::Result<Vec<Row>> {
        let snapshot = self.collector.for_demand(d)?;
        let mut apps: HashSet<u32> = HashSet::new();
        let grouped = matches!(
            d,
            Demand::List {
                page: crate::sampling::Page::Processes,
                ..
            }
        );
        if grouped {
            unsafe {
                EnumWindows(Some(visible_window), LPARAM((&raw mut apps) as isize))
                    .map_err(io::Error::other)?;
            }
        }
        let windows = std::env::var("SystemRoot")
            .unwrap_or_default()
            .to_lowercase()
            + "\\";
        let cores = std::thread::available_parallelism()?.get() as f64;
        let mut next = HashMap::with_capacity(snapshot.processes.len());
        let mut rows = Vec::with_capacity(snapshot.processes.len());
        for process in snapshot.processes {
            if cancel() {
                return Err(io::ErrorKind::Interrupted.into());
            }
            let id = process.id;
            let fields = d.fields(id.pid);
            let mut meta = self.cache.remove(&id).unwrap_or_default();
            let cpu = process.cpu_100ns.and_then(|n| {
                let (prev, t) = meta.sample.replace((snapshot.at, n))?;
                let elapsed = snapshot.at.duration_since(prev).as_secs_f64();
                if elapsed <= 0. {
                    return None;
                }
                Some((n.checked_sub(t)? as f64 / (elapsed * 100000. * cores)).min(100.))
            });
            if (grouped || fields.path || fields.publisher) && meta.path.is_none() {
                meta.path = Some(
                    open(id, PROCESS_ACCESS_RIGHTS(0))
                        .and_then(|h| path_of(*h))
                        .unwrap_or_default(),
                );
            }
            let path = meta.path.clone().unwrap_or_default();
            if fields.publisher && meta.company.is_none() {
                meta.company = Some(publisher(&path).unwrap_or_default());
            }
            let group = if apps.contains(&id.pid) {
                Group::App
            } else if process.session == 0 || path.to_lowercase().starts_with(&windows) {
                Group::Windows
            } else {
                Group::Background
            };
            let publisher = meta.company.clone().unwrap_or_default();
            rows.push(Row {
                process,
                cpu,
                path,
                publisher,
                group,
            });
            next.insert(id, meta);
        }
        self.cache = next;
        Ok(rows)
    }
}
pub mod actions;
pub mod history;
pub mod performance;
pub mod services;
pub mod sessions;
pub mod startup;
