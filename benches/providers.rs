use shanami_task_manager::collect::{CachedCollector, Collector};
use std::time::{Duration, Instant};
use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System};
use windows::Win32::Foundation::FILETIME;
use windows::Win32::System::ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS_EX2};
use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};

fn reference() -> (u64, u64, u64, u64) {
    let mut times = [FILETIME::default(); 4];
    let [c, e, k, u] = &mut times;
    let mut memory = PROCESS_MEMORY_COUNTERS_EX2::default();
    let size = size_of_val(&memory) as u32;
    unsafe {
        let handle = GetCurrentProcess();
        GetProcessTimes(handle, c, e, k, u).unwrap();
        K32GetProcessMemoryInfo(handle, (&raw mut memory).cast(), size)
            .ok()
            .unwrap();
    }
    let ticks = |t: FILETIME| (u64::from(t.dwHighDateTime) << 32) | u64::from(t.dwLowDateTime);
    (
        ticks(*c),
        ticks(*k) + ticks(*u),
        memory.WorkingSetSize as u64,
        memory.PrivateWorkingSetSize as u64,
    )
}

fn main() {
    let args: Vec<_> = std::env::args()
        .skip(1)
        .filter(|x| x != "--bench")
        .collect();
    let (mode, interval, count) = match args.as_slice() {
        [] => ("cached", 100, 3),
        [mode, ms]
            if matches!(
                mode.as_str(),
                "windows" | "cached" | "viewport" | "visible" | "sysinfo" | "compare"
            ) =>
        {
            let ms: u64 = ms.parse().unwrap();
            assert!(matches!(ms, 100 | 1000));
            (mode.as_str(), ms, 60000 / ms)
        }
        _ => panic!("Expected windows|cached|viewport|visible|sysinfo|compare 100|1000"),
    };
    let use_cache = matches!(mode, "cached" | "viewport" | "visible");
    if use_cache {
        eprintln!(
            "thread affinity {}",
            shanami_task_manager::collect::prefer_local_sampling()
        );
    }
    let mut collector = Collector::default();
    let mut cached = CachedCollector::default();
    let mut system = System::new().unwrap();
    let pid = std::process::id();
    let mut visible = std::collections::HashSet::new();
    let fields = ProcessRefreshKind::nothing().with_cpu().with_memory();
    let start = Instant::now();
    let mut results = Vec::with_capacity(count as usize);
    println!(
        "mode,interval_ms,tick,start_ns,windows_ns,sysinfo_ns,windows_count,sysinfo_count,missing_in_sysinfo,windows_cpu_100ns,sysinfo_cpu_ms,before_cpu_100ns,after_cpu_100ns,windows_ws,sysinfo_ws,before_ws,after_ws,private_ws"
    );
    for tick in 0..count {
        std::thread::sleep(Duration::from_millis(interval * tick).saturating_sub(start.elapsed()));
        let before = reference();
        let begin = Instant::now();
        let native = (mode != "sysinfo").then(|| {
            if mode == "viewport" || mode == "visible" {
                let needed = |id| visible.is_empty() || visible.contains(&id);
                let frame = if mode == "visible" {
                    cached.visible_snapshot(needed)
                } else {
                    cached.snapshot_for(true, needed)
                }
                .unwrap();
                visible.clear();
                visible.insert(pid);
                visible.extend(
                    frame
                        .processes
                        .iter()
                        .filter(|p| p.id.pid != pid)
                        .cycle()
                        .skip(tick as usize)
                        .take(39)
                        .map(|p| p.id.pid),
                );
                frame
            } else if mode == "cached" {
                cached.snapshot(true, true).unwrap()
            } else {
                collector.snapshot(true, true).unwrap()
            }
        });
        let middle = Instant::now();
        if mode != "windows" && !use_cache {
            system.refresh_processes_specifics(ProcessesToUpdate::All, true, fields);
        }
        let end = Instant::now();
        let after = reference();
        let own = native
            .as_ref()
            .map(|s| s.processes.iter().find(|p| p.id.pid == pid).unwrap());
        if let Some(p) = own {
            assert_eq!(p.id.created_100ns, before.0);
            assert!((before.1..=after.1).contains(&p.cpu_100ns.unwrap()));
        }
        let other = system.process(Pid::from_u32(pid));
        let missing = native.as_ref().filter(|_| mode == "compare").map(|s| {
            s.processes
                .iter()
                .filter(|p| system.process(Pid::from_u32(p.id.pid)).is_none())
                .count()
        });
        let field = |x: Option<u64>| x.map(|n| n.to_string()).unwrap_or_default();
        let row = format!(
            "{mode},{interval},{tick},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{}",
            begin.duration_since(start).as_nanos(),
            field(own.map(|_| middle.duration_since(begin).as_nanos() as u64)),
            field(other.map(|_| end.duration_since(middle).as_nanos() as u64)),
            field(native.as_ref().map(|s| s.processes.len() as u64)),
            field(other.map(|_| system.processes().len() as u64)),
            field(missing.map(|n| n as u64)),
            field(own.and_then(|p| p.cpu_100ns)),
            field(other.map(|p| p.accumulated_cpu_time())),
            before.1,
            after.1,
            field(own.and_then(|p| p.working_set_bytes)),
            field(other.map(|p| p.memory())),
            before.2,
            after.2,
            after.3
        );
        results.push(row);
    }
    std::thread::sleep(Duration::from_millis(interval * count).saturating_sub(start.elapsed()));
    if use_cache {
        eprintln!("fallbacks {}", cached.fallback_count);
    }
    for row in results {
        println!("{row}");
    }
}
