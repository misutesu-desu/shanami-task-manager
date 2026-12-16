use shanami_prototypes::COLUMNS;
use shanami_task_manager::collect::Collector;
use std::time::Duration;

fn main() {
    let mut source = Collector::default();
    let mut previous = source.snapshot(true, true).unwrap();
    let threads = std::thread::available_parallelism().unwrap().get() as f64;
    for _ in 0..COLUMNS {
        std::thread::sleep(Duration::from_millis(100));
        let current = source.snapshot(true, true).unwrap();
        let baseline: std::collections::HashMap<_, _> = previous
            .processes
            .iter()
            .map(|p| (p.id, p.cpu_100ns.unwrap()))
            .collect();
        let delta: u64 = current
            .processes
            .iter()
            .filter_map(|p| p.cpu_100ns?.checked_sub(*baseline.get(&p.id)?))
            .sum();
        let capacity =
            current.at.duration_since(previous.at).as_secs_f64() * 10_000_000.0 * threads;
        print!("{} ", (delta as f64 / capacity).clamp(0., 1.));
        previous = current;
    }
    println!();
    previous.processes.sort_unstable_by_key(|p| p.id);
    for row in previous.processes {
        println!(
            "{:>7}      {:>9.1} MB      {}",
            row.id.pid,
            row.working_set_bytes.unwrap() as f64 / 1e6,
            row.name.replace(['\r', '\n'], " ")
        );
    }
}
