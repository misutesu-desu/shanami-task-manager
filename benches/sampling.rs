use shanami_task_manager::{collect::CachedCollector, sampling::*};
use std::{
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};

fn main() {
    let seconds = if std::env::args().any(|a| a == "--measure") {
        60
    } else {
        1
    };
    let (tx, rx) = mpsc::sync_channel(1);
    let count = Arc::new(AtomicUsize::new(0));
    let reads = count.clone();
    let sampler = Sampler::new(
        move || {
            let reads = reads.clone();
            let mut source = CachedCollector::default();
            move |d: &Demand, _: &dyn Fn() -> bool| {
                reads.fetch_add(1, Ordering::Relaxed);
                let start = Instant::now();
                let frame = source.for_demand(d).unwrap();
                (start, start.elapsed(), frame)
            }
        },
        move || {
            let _ = tx.try_send(());
        },
    )
    .unwrap();
    let columns = Fields {
        cpu: true,
        memory: true,
        ..Fields::default()
    };
    let request = |visible| Demand::for_page(Page::Processes, columns, Fields::default(), visible);
    sampler.configure(request(vec![]), 1000).unwrap();
    rx.recv_timeout(Duration::from_secs(3)).unwrap();
    let (_, _, initial) = sampler.take().unwrap();
    let ids: Vec<_> = initial
        .processes
        .iter()
        .take(40)
        .map(|p| p.id.pid)
        .collect();
    let mut log = Vec::new();
    let window = Duration::from_secs(seconds);
    for ms in [100, 1000] {
        let begin = Instant::now();
        sampler.configure(request(ids.clone()), ms).unwrap();
        while let Ok(()) = rx.recv_timeout(window.saturating_sub(begin.elapsed())) {
            if let Some((start, cost, frame)) = sampler.take() {
                let active = frame
                    .processes
                    .iter()
                    .filter(|p| p.cpu_100ns.is_some() || p.working_set_bytes.is_some())
                    .count();
                assert!(active > 0 && active <= ids.len());
                log.push((
                    ms,
                    start.duration_since(begin).as_nanos(),
                    cost.as_nanos(),
                    frame.processes.len(),
                    active,
                ));
            }
            if begin.elapsed() >= window {
                break;
            }
        }
        sampler.configure(None, ms).unwrap();
        while rx.try_recv().is_ok() {}
    }
    let previous = count.load(Ordering::Relaxed);
    std::thread::sleep(window);
    assert_eq!(count.load(Ordering::Relaxed), previous);
    assert!(sampler.take().is_none());
    eprintln!("hidden_seconds={seconds} hidden_reads=0");
    println!("interval_ms,start_ns,read_ns,rows,active");
    for (ms, start, cost, rows, active) in log {
        println!("{ms},{start},{cost},{rows},{active}");
    }
}
