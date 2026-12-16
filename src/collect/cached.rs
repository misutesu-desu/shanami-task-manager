use super::*;
use std::collections::HashMap;
use windows::Wdk::System::SystemServices::VM_COUNTERS;
use windows::Wdk::System::Threading::{NtQueryInformationProcess, ProcessVmCounters};
use windows::Win32::Foundation::{FILETIME, HANDLE};
use windows::Win32::System::ProcessStatus::K32EnumProcesses;
use windows::Win32::System::RemoteDesktop::ProcessIdToSessionId;
use windows::Win32::System::Threading::{
    GetProcessTimes, OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
    QueryFullProcessImageNameW,
};
use windows::core::{Owned, PWSTR};

/// Apply only on the dedicated collector thread, leaving the UI on the default scheduler.
pub fn prefer_local_sampling() -> bool {
    use windows::Win32::System::Threading::{
        GetCurrentProcess, GetCurrentThread, GetProcessAffinityMask, SetThreadAffinityMask,
    };
    let (mut available, mut system) = (0, 0);
    unsafe {
        if GetProcessAffinityMask(GetCurrentProcess(), &mut available, &mut system).is_err()
            || available.count_ones() < 4
        {
            return false;
        }
        let slot = 1usize << available.trailing_zeros();
        let rest = available & !slot;
        let rest = rest & (rest - 1);
        SetThreadAffinityMask(GetCurrentThread(), 1usize << rest.trailing_zeros()) != 0
    }
}

struct Entry {
    handle: Owned<HANDLE>,
    name: String,
    session: u32,
    seen: bool,
}

impl Entry {
    fn open(pid: u32) -> windows::core::Result<Self> {
        let handle =
            unsafe { Owned::new(OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid)?) };
        let mut path = [0u16; 1024];
        let mut length = path.len() as u32;
        let mut session = 0;
        unsafe {
            if QueryFullProcessImageNameW(
                *handle,
                PROCESS_NAME_WIN32,
                PWSTR(path.as_mut_ptr()),
                &mut length,
            )
            .is_err()
            {
                length = 0;
            }
            ProcessIdToSessionId(pid, &mut session)?;
        }
        let name =
            String::from_utf16_lossy(path[..length as usize].rsplit(|c| *c == 92).next().unwrap());
        Ok(Self {
            handle,
            name,
            session,
            seen: true,
        })
    }

    fn sample(&mut self, pid: u32, cpu: bool, memory: bool) -> Option<Process> {
        let mut times = [FILETIME::default(); 4];
        let [creation, exit, kernel, user] = &mut times;
        unsafe {
            GetProcessTimes(*self.handle, creation, exit, kernel, user).ok()?;
        }
        let ticks = |t: FILETIME| (u64::from(t.dwHighDateTime) << 32) | u64::from(t.dwLowDateTime);
        if ticks(*exit) != 0 {
            return None;
        }
        let working_set_bytes = if memory {
            let mut counters = VM_COUNTERS::default();
            unsafe {
                NtQueryInformationProcess(
                    *self.handle,
                    ProcessVmCounters,
                    (&raw mut counters).cast(),
                    size_of::<VM_COUNTERS>() as u32,
                    std::ptr::null_mut(),
                )
                .ok()
                .ok()?;
            }
            Some(counters.WorkingSetSize as u64)
        } else {
            None
        };
        self.seen = true;
        Some(Process {
            id: Identity {
                pid,
                created_100ns: ticks(*creation),
            },
            name: self.name.clone(),
            session: self.session,
            cpu_100ns: cpu.then(|| ticks(*kernel) + ticks(*user)),
            working_set_bytes,
        })
    }
}

#[derive(Default)]
pub struct CachedCollector {
    entries: HashMap<u32, Entry>,
    ids: Vec<u32>,
    fallback: Collector,
    pub fallback_count: u64,
    metadata: HashMap<u32, (u64, Process)>,
    basic: Collector,
}

impl CachedCollector {
    pub fn for_demand(&mut self, demand: &crate::sampling::Demand) -> io::Result<Snapshot> {
        use crate::sampling::Demand;
        let mut frame = match demand {
            Demand::List {
                columns,
                required,
                visible,
                ..
            } if !required.cpu && !required.memory && !visible.is_empty() => {
                self.visible_fields(|pid| visible.contains(&pid), columns.cpu, columns.memory)?
            }
            Demand::List {
                columns, required, ..
            } => self.snapshot_for(columns.cpu || required.cpu, |pid| demand.fields(pid).memory)?,
            Demand::Users => self.snapshot(true, true)?,
            _ => return Err(io::ErrorKind::InvalidInput.into()),
        };
        for row in &mut frame.processes {
            let fields = demand.fields(row.id.pid);
            if !fields.cpu {
                row.cpu_100ns = None;
            }
            if !fields.memory {
                row.working_set_bytes = None;
            }
        }
        Ok(frame)
    }

    pub fn visible_snapshot(&mut self, visible: impl Fn(u32) -> bool) -> io::Result<Snapshot> {
        self.visible_fields(visible, true, true)
    }

    fn visible_fields(
        &mut self,
        visible: impl Fn(u32) -> bool,
        cpu: bool,
        memory: bool,
    ) -> io::Result<Snapshot> {
        // Windows 11 SDK winternl.h SYSTEM_BASICPROCESS_INFORMATION keeps a sequence
        // number across reads. Never reuse metadata based on a PID alone.
        let Ok(mut bytes) = self.basic.query(SYSTEM_INFORMATION_CLASS(252)) else {
            return self.snapshot_for(cpu, |pid| memory && visible(pid));
        };
        let mut rows = Vec::with_capacity(self.metadata.len());
        let mut next = HashMap::with_capacity(self.metadata.len());
        let mut denied = HashMap::new();
        let mut missing = false;
        loop {
            let hdr = bytes.get(..48).ok_or(io::ErrorKind::InvalidData)?;
            let step = u32::from_le_bytes(hdr[..4].try_into().unwrap()) as usize;
            let pid = u32::from_le_bytes(hdr[8..12].try_into().unwrap());
            let sequence = u64::from_le_bytes(hdr[24..32].try_into().unwrap());
            if pid != 0 {
                let existing = self.metadata.remove(&pid).filter(|(s, _)| *s == sequence);
                if existing.is_none() {
                    self.entries.remove(&pid);
                }
                let show = visible(pid);
                let row = if existing.is_some() && !show {
                    existing.map(|(_, row)| row)
                } else {
                    if let std::collections::hash_map::Entry::Vacant(slot) = self.entries.entry(pid)
                        && let Ok(item) = Entry::open(pid)
                    {
                        slot.insert(item);
                    }
                    self.entries
                        .get_mut(&pid)
                        .and_then(|item| item.sample(pid, show && cpu, show && memory))
                };
                if let Some(mut row) = row {
                    missing |= row.name.is_empty();
                    rows.push(row.clone());
                    row.cpu_100ns = None;
                    row.working_set_bytes = None;
                    next.insert(pid, (sequence, row));
                } else {
                    denied.insert(pid, sequence);
                    missing = true;
                }
            }
            if step == 0 {
                break;
            }
            if step < 48 {
                return Err(io::ErrorKind::InvalidData.into());
            }
            bytes = bytes.get(step..).ok_or(io::ErrorKind::InvalidData)?;
        }
        self.metadata = next;
        self.entries
            .retain(|pid, _| self.metadata.contains_key(pid));
        if missing {
            let full = self.snapshot_for(cpu, |pid| memory && visible(pid))?;
            for row in &full.processes {
                if let Some(&sequence) = denied.get(&row.id.pid) {
                    let mut metadata = row.clone();
                    metadata.cpu_100ns = None;
                    metadata.working_set_bytes = None;
                    self.metadata.insert(row.id.pid, (sequence, metadata));
                }
                if let Some((_, cached)) = self.metadata.get_mut(&row.id.pid)
                    && cached.id == row.id
                {
                    cached.name.clone_from(&row.name);
                }
            }
            return Ok(full);
        }
        Ok(Snapshot {
            at: Instant::now(),
            processes: rows,
        })
    }

    pub fn snapshot(&mut self, cpu: bool, memory: bool) -> io::Result<Snapshot> {
        self.snapshot_for(cpu, |_| memory)
    }

    pub fn snapshot_for(
        &mut self,
        cpu: bool,
        needs_memory: impl Fn(u32) -> bool,
    ) -> io::Result<Snapshot> {
        if self.ids.is_empty() {
            self.ids.resize(1024, 0);
        }
        let mut used = 0;
        loop {
            let bytes = u32::try_from(size_of_val(self.ids.as_slice()))
                .map_err(|_| io::ErrorKind::OutOfMemory)?;
            unsafe {
                K32EnumProcesses(self.ids.as_mut_ptr(), bytes, &mut used)
                    .ok()
                    .map_err(io::Error::other)?;
            }
            if used < bytes {
                break;
            }
            self.ids.resize(self.ids.len() * 2, 0);
        }
        let mut processes = Vec::with_capacity(used as usize / 4);
        for item in self.entries.values_mut() {
            item.seen = false;
        }
        let mut missing = false;
        for &pid in &self.ids[..used as usize / 4] {
            if pid == 0 {
                continue;
            }
            if let std::collections::hash_map::Entry::Vacant(slot) = self.entries.entry(pid)
                && let Ok(entry) = Entry::open(pid)
            {
                slot.insert(entry);
            }
            if let Some(row) = self
                .entries
                .get_mut(&pid)
                .and_then(|item| item.sample(pid, cpu, needs_memory(pid)))
            {
                missing |= row.name.is_empty();
                processes.push(row);
            } else {
                missing = true;
            }
        }
        self.entries.retain(|_, item| item.seen);
        // A denied handle or a racing exit must not silently remove a row.
        if missing {
            self.fallback_count += 1;
            let mut full = self.fallback.snapshot(cpu, true)?;
            for row in &mut full.processes {
                if !needs_memory(row.id.pid) {
                    row.working_set_bytes = None;
                }
                if let Some(entry) = self.entries.get_mut(&row.id.pid)
                    && entry.name.is_empty()
                    && entry
                        .sample(row.id.pid, false, false)
                        .is_some_and(|p| p.id == row.id)
                {
                    entry.name.clone_from(&row.name);
                }
            }
            return Ok(full);
        }
        Ok(Snapshot {
            at: Instant::now(),
            processes,
        })
    }
}
