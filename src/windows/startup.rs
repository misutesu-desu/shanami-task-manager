use super::*;
use std::path::PathBuf;
use windows::Win32::System::Registry::*;
const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const RUN32: &str = r"Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Run";
const OWN: &str = "Shanami Task Manager";
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub name: String,
    pub user: bool,
    pub source: &'static str,
    pub enabled: Option<bool>,
    pub command: String,
}
impl Entry {
    fn root(&self) -> HKEY {
        if self.user {
            HKEY_CURRENT_USER
        } else {
            HKEY_LOCAL_MACHINE
        }
    }
    fn key(&self) -> Vec<u16> {
        wide(&format!(
            r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\{}",
            self.source
        ))
    }
    fn state(&self) -> Option<bool> {
        let mut bytes = [0u8; 12];
        let mut size = 12;
        let status = unsafe {
            RegGetValueW(
                self.root(),
                PCWSTR(self.key().as_ptr()),
                PCWSTR(wide(&self.name).as_ptr()),
                RRF_RT_REG_BINARY,
                None,
                Some(bytes.as_mut_ptr().cast()),
                Some(&mut size),
            )
        };
        match status {
            ERROR_FILE_NOT_FOUND => Some(true),
            ERROR_SUCCESS if size == 12 => decode(bytes),
            _ => None,
        }
    }
    pub fn toggle(&self) -> io::Result<()> {
        if !entries()?.contains(self) {
            return Err(io::ErrorKind::NotFound.into());
        }
        let enabled = self.enabled.ok_or(io::ErrorKind::Unsupported)?;
        let mut bytes = [0u8; 12];
        bytes[0] = if enabled { 3 } else { 2 };
        if enabled {
            let ticks = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_err(io::Error::other)?
                .as_nanos()
                / 100
                + 116444736000000000;
            bytes[4..].copy_from_slice(&(ticks as u64).to_le_bytes());
        }
        unsafe {
            RegSetKeyValueW(
                self.root(),
                PCWSTR(self.key().as_ptr()),
                PCWSTR(wide(&self.name).as_ptr()),
                REG_BINARY.0,
                Some(bytes.as_ptr().cast()),
                12,
            )
            .ok()
            .map_err(|e| io::Error::from_raw_os_error(e.code().0 & 65535))?;
        }
        if self.state() != Some(!enabled) {
            return Err(io::ErrorKind::InvalidData.into());
        }
        Ok(())
    }
}
fn decode(bytes: [u8; 12]) -> Option<bool> {
    match u32::from_le_bytes(bytes[..4].try_into().unwrap()) {
        2 | 6 => Some(true),
        3 | 7 => Some(false),
        _ => None,
    }
}
pub fn entries() -> io::Result<Vec<Entry>> {
    let mut all = vec![];
    for user in [true, false] {
        let root = if user {
            HKEY_CURRENT_USER
        } else {
            HKEY_LOCAL_MACHINE
        };
        let mut push = |name: String, command: String, source| {
            if name.is_empty() || command.is_empty() {
                return;
            }
            let mut item = Entry {
                name,
                command,
                user,
                source,
                enabled: None,
            };
            item.enabled = item.state();
            all.push(item);
        };
        for (path, source) in [(RUN, "Run"), (RUN32, "Run32")] {
            if user && path == RUN32 {
                continue;
            }
            unsafe {
                let mut key = HKEY::default();
                if RegOpenKeyExW(
                    root,
                    PCWSTR(wide(path).as_ptr()),
                    None,
                    KEY_QUERY_VALUE,
                    &mut key,
                ) != ERROR_SUCCESS
                {
                    continue;
                }
                let mut name = vec![0u16; 16384];
                let mut command = vec![0u16; 32768];
                for index in 0.. {
                    let mut len = name.len() as u32;
                    let mut size = (command.len() * 2) as u32;
                    let mut kind = 0;
                    let status = RegEnumValueW(
                        key,
                        index,
                        Some(PWSTR(name.as_mut_ptr())),
                        &mut len,
                        None,
                        Some(&mut kind),
                        Some(command.as_mut_ptr().cast()),
                        Some(&mut size),
                    );
                    if status == ERROR_MORE_DATA {
                        continue;
                    }
                    if status != ERROR_SUCCESS {
                        break;
                    }
                    if kind == REG_SZ.0 || kind == REG_EXPAND_SZ.0 {
                        push(
                            String::from_utf16_lossy(&name[..len as usize]),
                            String::from_utf16_lossy(&command[..size as usize / 2])
                                .trim_end_matches('\0')
                                .into(),
                            source,
                        );
                    }
                }
                let _ = RegCloseKey(key);
            }
        }
        if let Some(base) = std::env::var_os(if user { "APPDATA" } else { "PROGRAMDATA" })
            && let Ok(files) = std::fs::read_dir(
                PathBuf::from(base).join(r"Microsoft\Windows\Start Menu\Programs\Startup"),
            )
        {
            for file in files.flatten() {
                let name = file.file_name().to_string_lossy().into_owned();
                if !name.eq_ignore_ascii_case("desktop.ini") && file.path().is_file() {
                    push(
                        name,
                        file.path().to_string_lossy().into_owned(),
                        "StartupFolder",
                    )
                }
            }
        }
    }
    all.sort_by_cached_key(|e| e.name.to_lowercase());
    Ok(all)
}
fn own() -> io::Result<Option<Entry>> {
    Ok(entries()?
        .into_iter()
        .find(|e| e.user && e.name == OWN && e.source == "Run"))
}
fn command() -> io::Result<String> {
    Ok(format!("\"{}\"", std::env::current_exe()?.display()))
}
pub fn at_login() -> io::Result<bool> {
    let cmd = command()?;
    Ok(own()?.is_some_and(|e| e.command == cmd && e.enabled == Some(true)))
}
pub fn login(enabled: bool) -> io::Result<()> {
    let cmd = command()?;
    let entry = own()?;
    if entry.as_ref().is_some_and(|e| e.command != cmd) {
        return Err(io::ErrorKind::AlreadyExists.into());
    }
    let key = wide(RUN);
    let name = wide(OWN);
    unsafe {
        let status = if enabled {
            let text = wide(&cmd);
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                PCWSTR(key.as_ptr()),
                PCWSTR(name.as_ptr()),
                REG_SZ.0,
                Some(text.as_ptr().cast()),
                (text.len() * 2) as u32,
            )
        } else {
            RegDeleteKeyValueW(
                HKEY_CURRENT_USER,
                PCWSTR(key.as_ptr()),
                PCWSTR(name.as_ptr()),
            )
        };
        status.ok().map_err(io::Error::other)?;
    }
    if enabled
        && let Some(e) = own()?
        && e.enabled == Some(false)
    {
        e.toggle()?
    }
    if at_login()? != enabled {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok(())
}
#[test]
fn status() {
    for (v, want) in [(2, Some(true)), (3, Some(false)), (0, None), (255, None)] {
        let mut b = [0; 12];
        b[0] = v;
        assert_eq!(decode(b), want)
    }
    assert!(entries().is_ok())
}
