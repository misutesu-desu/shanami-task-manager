use super::*;
use windows::Win32::System::RemoteDesktop::*;
pub struct Session {
    pub id: u32,
    pub name: String,
    pub active: bool,
    pub count: usize,
    pub cpu: Option<f64>,
    pub bytes: Option<u64>,
    pub partial_cpu: bool,
    pub partial_memory: bool,
}
fn totals<T: std::ops::Add<Output = T>>(
    values: impl Iterator<Item = Option<T>>,
) -> (Option<T>, bool) {
    let mut missing = false;
    let sum = values
        .inspect(|value| missing |= value.is_none())
        .flatten()
        .reduce(|a, b| a + b);
    let partial = missing && sum.is_some();
    (sum, partial)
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
            let processes = rows.iter().filter(|r| r.process.session == id);
            let (cpu, partial_cpu) = totals(processes.clone().map(|p| p.cpu));
            let (bytes, partial_memory) =
                totals(processes.clone().map(|p| p.process.working_set_bytes));
            result.push(Session {
                id,
                name: text,
                active: session.State == WTSActive,
                count: processes.count(),
                partial_cpu,
                partial_memory,
                cpu,
                bytes,
            });
        }
        WTSFreeMemory(data.cast());
        Ok(result)
    }
}
#[test]
fn distinguish_incomplete_totals() {
    assert_eq!(totals([None::<u64>, None].into_iter()), (None, false));
    assert_eq!(totals([Some(0), None].into_iter()), (Some(0), true));
    assert_eq!(totals([Some(0), Some(0)].into_iter()), (Some(0), false));
    assert_eq!(
        totals([Some(3.5), None, Some(2.25)].into_iter()),
        (Some(5.75), true)
    );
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
