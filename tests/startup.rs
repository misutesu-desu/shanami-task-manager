use shanami_task_manager::windows::{startup, wide};
use windows::{
    Win32::System::Registry::*,
    core::{PCWSTR, w},
};

// Keep this test in its own binary. The predefined-key override affects the entire process.
struct Sandbox {
    path: Vec<u16>,
    key: HKEY,
}
impl Sandbox {
    fn new() -> Self {
        let path = wide(&format!(
            r"Software\ShanamiStartupTest-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let mut key = HKEY::default();
        let mut disposition = REG_CREATE_KEY_DISPOSITION::default();
        unsafe {
            RegCreateKeyExW(
                HKEY_CURRENT_USER,
                PCWSTR(path.as_ptr()),
                None,
                None,
                REG_OPTION_NON_VOLATILE,
                KEY_ALL_ACCESS,
                None,
                &mut key,
                Some(&mut disposition),
            )
            .ok()
            .unwrap();
            assert_eq!(disposition, REG_CREATED_NEW_KEY);
            let sandbox = Self { path, key };
            RegOverridePredefKey(HKEY_CURRENT_USER, Some(key))
                .ok()
                .unwrap();
            sandbox
        }
    }
}
impl Drop for Sandbox {
    fn drop(&mut self) {
        unsafe {
            RegOverridePredefKey(HKEY_CURRENT_USER, None).ok().unwrap();
            RegCloseKey(self.key).ok().unwrap();
            RegDeleteTreeW(HKEY_CURRENT_USER, PCWSTR(self.path.as_ptr()))
                .ok()
                .unwrap();
        }
    }
}
#[test]
fn isolated_sign_in_and_startup_status() {
    let sandbox = Sandbox::new();
    assert!(!startup::at_login().unwrap());
    startup::login(true).unwrap();
    assert!(startup::at_login().unwrap());
    let item = startup::entries()
        .unwrap()
        .into_iter()
        .find(|e| e.user && e.name == "Shanami Task Manager" && e.source == "Run")
        .unwrap();
    assert_eq!(
        item.command,
        format!("\"{}\"", std::env::current_exe().unwrap().display())
    );
    item.toggle().unwrap();
    assert!(!startup::at_login().unwrap());
    assert_eq!(
        item.toggle().unwrap_err().kind(),
        std::io::ErrorKind::NotFound
    );
    startup::login(true).unwrap();
    assert!(startup::at_login().unwrap());
    startup::login(false).unwrap();
    assert!(!startup::at_login().unwrap());
    let path = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");
    let name = w!("Shanami Task Manager");
    let other = wide("other");
    unsafe {
        RegSetKeyValueW(
            sandbox.key,
            path,
            name,
            REG_SZ.0,
            Some(other.as_ptr().cast()),
            (other.len() * 2) as u32,
        )
        .ok()
        .unwrap();
    }
    for enabled in [true, false] {
        assert_eq!(
            startup::login(enabled).unwrap_err().kind(),
            std::io::ErrorKind::AlreadyExists
        );
    }
    let data = [0x51u8, 0x42, 0x33];
    unsafe {
        RegSetKeyValueW(
            sandbox.key,
            path,
            name,
            REG_BINARY.0,
            Some(data.as_ptr().cast()),
            data.len() as u32,
        )
        .ok()
        .unwrap();
    }
    assert!(startup::login(true).is_err());
    assert!(startup::login(false).is_err());
    let mut actual = [0u8; 3];
    unsafe {
        RegGetValueW(
            sandbox.key,
            path,
            name,
            RRF_RT_REG_BINARY,
            None,
            Some(actual.as_mut_ptr().cast()),
            Some(&mut 3),
        )
        .ok()
        .unwrap();
    }
    assert_eq!(actual, data);
}
