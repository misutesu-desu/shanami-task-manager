use super::*;
use windows::Win32::System::RemoteDesktop::*;
pub struct Session {
    pub id: u32,
    pub name: String,
    pub active: bool,
    pub count: usize,
    pub cpu: Option<f64>,
    pub bytes: Option<u64>,
}
pub fn sessions(rows: &[Row]) -> io::Result<Vec<Session>> {
    unsafe {
        let mut data = std::ptr::null_mut();
        let mut n = 0;
        WTSEnumerateSessionsW(None, 0, 1, &mut data, &mut n).map_err(io::Error::other)?;
        let mut result = vec![];
        for i in 0..n {
            let session = &*data.add(i as usize);
            let id = session.SessionId;
            let mut name = PWSTR::null();
            if WTSQuerySessionInformationW(None, id, WTSUserName, &mut name, &mut 0).is_err() {
                continue;
            }
            let text = name.to_string().unwrap_or_default();
            WTSFreeMemory(name.0.cast());
            if text.is_empty() {
                continue;
            }
            let processes: Vec<_> = rows.iter().filter(|r| r.process.session == id).collect();
            let cpu = processes.iter().filter_map(|p| p.cpu).reduce(|a, b| a + b);
            let bytes = processes
                .iter()
                .filter_map(|p| p.process.working_set_bytes)
                .reduce(|a, b| a + b);
            result.push(Session {
                id,
                name: text,
                active: session.State == WTSActive,
                count: processes.len(),
                cpu,
                bytes,
            });
        }
        WTSFreeMemory(data.cast());
        Ok(result)
    }
}
#[test]
fn enumerate() {
    let sessions = sessions(&[]).unwrap();
    assert!(
        sessions
            .iter()
            .all(|s| !s.name.is_empty() && s.bytes.is_none() && s.cpu.is_none())
    );
}
