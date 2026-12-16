mod support;

use std::hint::black_box;
use std::time::{Duration, Instant};
use support::*;

fn main() {
    let args: Vec<_> = std::env::args()
        .skip(1)
        .filter(|arg| arg != "--bench")
        .collect();
    let mut rows = Vec::with_capacity(ROWS);
    let (mut cpu, mut ram) = (Vec::new(), Vec::new());
    if args.is_empty() || args == ["--check"] {
        for tick in [0, 1, 9999, 10000] {
            refresh(&mut rows, tick);
            sort(&mut rows);
            filter(&rows, &mut cpu, &mut ram);
            assert_eq!((rows.len(), cpu.len(), ram.len()), (10000, 2, 4990));
            assert_eq!(cpu, [rows[0].id, rows[1].id]);
        }
        println!("Synthetic validation only. No timings collected.");
        return;
    }
    let [mode, build, profile, interval, seconds, repeats] = args.as_slice() else {
        panic!("Expected --measure BUILD PROFILE INTERVAL_MS SECONDS REPEATS");
    };
    assert_eq!(mode, "--measure");
    if cfg!(debug_assertions) {
        panic!("Use a release build");
    }
    for label in [build, profile] {
        assert!(!label.is_empty() && !label.contains([',', '\n', '\r']));
    }
    let ms: u64 = interval.parse().unwrap();
    assert!(matches!(ms, 100 | 1000));
    let seconds: u64 = seconds.parse().unwrap();
    let runs: u32 = repeats.parse().unwrap();
    assert!(runs > 0);
    let duration = Duration::from_secs(seconds);
    println!(
        "build,profile,scenario,interval_ms,seconds,run,tick,start_ns,generate_ns,sort_ns,filter_ns,rows,cpu_matches,ram_matches,target_rows,delta_rows,capacity,missed_before,missed_total,overrun_ns"
    );
    for run in 1..=runs {
        let mut schedule = Schedule::new(ms, seconds);
        let mut samples = Vec::new();
        let mut total = 0;
        let start = Instant::now();
        while let Some(due) = schedule.deadline() {
            std::thread::sleep(due.saturating_sub(start.elapsed()));
            let (slot, missed) = schedule.take(start.elapsed());
            total += missed;
            let Some(tick) = slot else { break };
            let begin = Instant::now();
            refresh(&mut rows, black_box(tick));
            let generated = Instant::now();
            sort(black_box(&mut rows));
            let sorted = Instant::now();
            filter(black_box(&rows), &mut cpu, &mut ram);
            black_box((&cpu, &ram));
            let end = Instant::now();
            let counts = (rows.len(), cpu.len(), ram.len());
            samples.push((tick, missed, begin, generated, sorted, end, counts));
        }
        std::thread::sleep(duration.saturating_sub(start.elapsed()));
        assert!(
            !samples.is_empty(),
            "Run {run} missed all {total} intervals"
        );
        let mut valid = true;
        for (tick, missed, begin, generated, sorted, end, counts) in samples {
            let delta = counts.0 as i64 - 10000;
            let status = if counts == (10000, 2, 4990) {
                "pass"
            } else {
                valid = false;
                "fail"
            };
            let overrun = end
                .duration_since(start)
                .saturating_sub(duration)
                .as_nanos();
            println!(
                "{build},{profile},synthetic,{ms},{seconds},{run},{tick},{},{},{},{},{},{},{},10000,{delta},{status},{missed},{total},{overrun}",
                begin.duration_since(start).as_nanos(),
                generated.duration_since(begin).as_nanos(),
                sorted.duration_since(generated).as_nanos(),
                end.duration_since(sorted).as_nanos(),
                counts.0,
                counts.1,
                counts.2
            );
        }
        assert!(valid, "Invalid synthetic results in run {run}");
    }
}
