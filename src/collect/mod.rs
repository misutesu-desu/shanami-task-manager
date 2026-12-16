use crate::model::{Identity, Process, Snapshot};
use std::{io, time::Instant};
use windows::Wdk::System::SystemInformation::{
    NtQuerySystemInformation, SYSTEM_INFORMATION_CLASS, SystemProcessInformation,
};
use windows::Win32::Foundation::STATUS_INFO_LENGTH_MISMATCH;
use windows::Win32::System::WindowsProgramming::SYSTEM_PROCESS_INFORMATION;
mod cached;
pub use cached::{CachedCollector, prefer_local_sampling};

#[derive(Default)]
pub struct Collector {
    buffer: Vec<u64>,
}

impl Collector {
    pub fn snapshot(&mut self, cpu: bool, memory: bool) -> io::Result<Snapshot> {
        let bytes = self.query(SystemProcessInformation)?;
        Ok(Snapshot {
            at: Instant::now(),
            processes: decode(bytes, cpu, memory)?,
        })
    }

    fn query(&mut self, class: SYSTEM_INFORMATION_CLASS) -> io::Result<&[u8]> {
        if self.buffer.is_empty() {
            self.buffer.resize(128 * 1024, 0);
        }
        loop {
            let mut used = 0;
            let size = size_of_val(self.buffer.as_slice());
            // The aligned buffer owns the embedded name strings until the next query.
            let status = unsafe {
                NtQuerySystemInformation(
                    class,
                    self.buffer.as_mut_ptr().cast(),
                    size as u32,
                    &mut used,
                )
            };
            if status == STATUS_INFO_LENGTH_MISMATCH {
                let needed = (used as usize + 128 * 1024).max(size + size / 2);
                if needed > u32::MAX as usize - 8 {
                    return Err(io::ErrorKind::OutOfMemory.into());
                }
                self.buffer.resize(needed.div_ceil(8), 0);
                continue;
            }
            status.ok().map_err(io::Error::other)?;
            let data =
                unsafe { std::slice::from_raw_parts(self.buffer.as_ptr().cast::<u8>(), size) };
            let bytes = data
                .get(..used as usize)
                .ok_or(io::ErrorKind::InvalidData)?;
            return Ok(bytes);
        }
    }
}

fn decode(bytes: &[u8], cpu: bool, memory: bool) -> io::Result<Vec<Process>> {
    let mut rows = Vec::with_capacity(512);
    let mut rest = bytes;
    let invalid = io::ErrorKind::InvalidData;
    loop {
        let header = rest
            .get(..size_of::<SYSTEM_PROCESS_INFORMATION>())
            .ok_or(invalid)?;
        let entry = unsafe {
            header
                .as_ptr()
                .cast::<SYSTEM_PROCESS_INFORMATION>()
                .read_unaligned()
        };
        let pid = entry.UniqueProcessId.0 as usize as u32;
        // Windows x64 exposes creation, user and kernel FILETIMEs inside Reserved1.
        let time =
            |offset| u64::from_le_bytes(entry.Reserved1[offset..offset + 8].try_into().unwrap());
        if pid != 0 {
            let name = entry.ImageName;
            let len = name.Length as usize;
            let text = if len == 0 {
                String::new()
            } else {
                let offset = (name.Buffer.0 as usize)
                    .checked_sub(bytes.as_ptr() as usize)
                    .ok_or(invalid)?;
                if !len.is_multiple_of(2) || len > name.MaximumLength as usize {
                    return Err(invalid.into());
                }
                let raw = bytes
                    .get(offset..)
                    .and_then(|s| s.get(..len))
                    .ok_or(invalid)?;
                char::decode_utf16(
                    raw.chunks_exact(2)
                        .map(|p| u16::from_le_bytes([p[0], p[1]])),
                )
                .map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER))
                .collect()
            };
            rows.push(Process {
                id: Identity {
                    pid,
                    created_100ns: time(24),
                },
                name: text,
                session: entry.SessionId,
                cpu_100ns: cpu.then(|| time(32).saturating_add(time(40))),
                working_set_bytes: memory.then_some(entry.WorkingSetSize as u64),
            });
        }
        let step = entry.NextEntryOffset as usize;
        if step == 0 {
            break;
        }
        if step < header.len() {
            return Err(invalid.into());
        }
        rest = rest.get(step..).ok_or(invalid)?;
    }
    Ok(rows)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn malformed_entries_are_rejected() {
        assert!(decode(&[], false, false).is_err());
        let mut data = [0; 512];
        data[0] = 1;
        assert!(decode(&data, false, false).is_err());
    }
    #[test]
    fn visible_counters_follow_the_same_process_instance() {
        let mut source = CachedCollector::default();
        let pid = std::process::id();
        let first = source.visible_snapshot(|_| true).unwrap();
        let second = source.visible_snapshot(|p| p == pid).unwrap();
        let a = first.processes.iter().find(|p| p.id.pid == pid).unwrap();
        let b = second.processes.iter().find(|p| p.id.pid == pid).unwrap();
        assert_eq!(a.id, b.id);
        assert_eq!(a.name, b.name);
        assert!(b.working_set_bytes.unwrap() > 0);
        assert!(b.cpu_100ns.unwrap() >= a.cpu_100ns.unwrap());
        let hidden = source.snapshot_for(false, |p| p != pid).unwrap();
        let c = hidden.processes.iter().find(|p| p.id.pid == pid).unwrap();
        assert_eq!((c.cpu_100ns, c.working_set_bytes), (None, None));
    }
    #[test]
    fn live_identity_and_counter_selection() {
        let mut source = Collector::default();
        let own = |snap: Snapshot| {
            snap.processes
                .into_iter()
                .find(|p| p.id.pid == std::process::id())
                .unwrap()
        };
        let first = own(source.snapshot(true, true).unwrap());
        assert!(first.id.created_100ns > 0 && first.working_set_bytes.unwrap() > 0);
        assert!(first.cpu_100ns.is_some() && !first.name.is_empty());
        let second = own(source.snapshot(false, false).unwrap());
        assert_eq!(first.id, second.id);
        assert_eq!((second.cpu_100ns, second.working_set_bytes), (None, None));
    }
}
