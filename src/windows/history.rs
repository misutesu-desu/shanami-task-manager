use super::*;
use std::{
    fs,
    io::{BufRead, BufReader},
    os::windows::process::CommandExt,
    path::PathBuf,
    process::{Command, Stdio},
    time::Duration,
};
#[derive(Default)]
pub struct Usage {
    pub name: String,
    pub duration: Option<u64>,
    pub cpu: Option<u64>,
    pub total: Option<u64>,
}
pub struct History {
    pub entries: Vec<Usage>,
    pub start: String,
    pub end: String,
}
struct Temp(PathBuf);
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn parse(reader: impl BufRead, cancel: &dyn Fn() -> bool) -> io::Result<History> {
    let mut lines = reader.split(b'\n');
    let head = lines.next().ok_or(io::ErrorKind::InvalidData)??;
    let head = String::from_utf8_lossy(&head);
    let names: Vec<_> = head
        .trim_start_matches('\u{feff}')
        .split(',')
        .map(str::trim)
        .collect();
    let position = |s| names.iter().position(|&v| v == s);
    let timestamp = position("TimeStamp").ok_or(io::ErrorKind::InvalidData)?;
    if position("AppId") != Some(0) {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let indexes = [
        position("TimeInMSec"),
        position("CPUEnergyConsumption"),
        position("TotalEnergyConsumption"),
    ];
    let mut entries = HashMap::<String, Usage>::new();
    let mut start = String::new();
    let mut end = String::new();
    for line in lines {
        if cancel() {
            return Err(io::ErrorKind::Interrupted.into());
        }
        let line = line?;
        let line = String::from_utf8_lossy(&line);
        let mut fields: Vec<_> = line.rsplitn(names.len(), ',').map(str::trim).collect();
        if fields.len() != names.len() {
            continue;
        }
        fields.reverse();
        let name = fields[0].trim_matches('"');
        let Some(time) = fields[timestamp].get(..19) else {
            continue;
        };
        if name.starts_with("EMI_") || name.is_empty() || !time.contains('T') {
            continue;
        }
        if start.is_empty() || time < start.as_str() {
            start = time.to_owned()
        }
        if time > end.as_str() {
            end = time.to_owned()
        }
        let item = entries.entry(name.to_owned()).or_insert_with(|| Usage {
            name: name.into(),
            ..Default::default()
        });
        for (field, index) in [&mut item.duration, &mut item.cpu, &mut item.total]
            .into_iter()
            .zip(indexes)
        {
            if let Some(n) = index.and_then(|i| fields[i].parse::<u64>().ok()) {
                *field = Some(field.unwrap_or_default().saturating_add(n));
            }
        }
    }
    let mut entries: Vec<_> = entries.into_values().collect();
    entries.sort_by_key(|row| std::cmp::Reverse((row.total, row.duration)));
    Ok(History {
        start: start.replace('T', " "),
        end: end.replace('T', " "),
        entries,
    })
}
pub fn read(cancel: &dyn Fn() -> bool) -> io::Result<History> {
    let folder = std::env::temp_dir().join(format!(
        "Shanami-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    ));
    fs::create_dir(&folder)?;
    let dir = Temp(folder);
    let file = dir.0.join("usage.csv");
    let exe = PathBuf::from(std::env::var_os("SystemRoot").ok_or(io::ErrorKind::NotFound)?)
        .join(r"System32\powercfg.exe");
    let mut child = Command::new(exe)
        .args(["/srumutil", "/csv", "/output"])
        .arg(&file)
        .creation_flags(0x08000000)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    let started = Instant::now();
    loop {
        if let Some(status) = child.try_wait()? {
            if !status.success() {
                return Err(io::Error::from_raw_os_error(status.code().unwrap_or(1)));
            }
            break;
        }
        if cancel() || started.elapsed().as_secs() > 45 {
            let _ = child.kill();
            let _ = child.wait();
            return Err(io::ErrorKind::Interrupted.into());
        }
        std::thread::sleep(Duration::from_millis(60));
    }
    parse(BufReader::new(fs::File::open(file)?), cancel)
}
#[test]
fn missing_columns_and_commas() {
    let h=parse(&b"AppId, TimeStamp, TimeInMSec, TotalEnergyConsumption\nA,B, 2026-01-01T01:00:00, 105, \nA,B, 2026-01-01T02:00:00, 7, 0"[..],&||false).unwrap();
    assert_eq!(h.entries.len(), 1);
    let row = &h.entries[0];
    assert_eq!(
        (row.name.as_str(), row.duration, row.cpu, row.total),
        ("A,B", Some(112), None, Some(0))
    );
    assert!(h.start < h.end);
}
