#[path = "../benches/support/mod.rs"]
mod support;

use std::time::Duration;
use support::*;

#[test]
fn late_wakeups_skip_stale_slots_and_count_the_tail_once() {
    let mut schedule = Schedule::new(100, 1);
    assert_eq!(schedule.take(Duration::ZERO), (Some(0), 0));
    assert_eq!(schedule.deadline(), Some(Duration::from_millis(100)));
    assert_eq!(schedule.take(Duration::from_millis(399)), (Some(3), 2));
    assert_eq!(schedule.take(Duration::from_millis(400)), (Some(4), 0));
    assert_eq!(schedule.take(Duration::from_secs(2)), (None, 5));
    assert_eq!(schedule.deadline(), None);
    assert_eq!(schedule.take(Duration::from_secs(3)), (None, 0));
}

#[test]
fn both_intervals_cover_the_exact_window_without_an_extra_sample() {
    for ms in [100, 1000] {
        let mut schedule = Schedule::new(ms, 2);
        for tick in 0..2000 / ms {
            let due = Duration::from_millis(tick * ms);
            assert_eq!(schedule.deadline(), Some(due));
            assert_eq!(schedule.take(due), (Some(tick as u32), 0));
        }
        assert_eq!(schedule.deadline(), None);
        let mut expired = Schedule::new(ms, 2);
        assert_eq!(
            expired.take(Duration::from_secs(2)),
            (None, (2000 / ms) as u32)
        );
    }
}

#[test]
fn repeated_snapshots_match_independent_filter_and_order_expectations() {
    for tick in [0, 1, 99, 9999, 10000, 10001] {
        let mut rows = Vec::new();
        refresh(&mut rows, tick);
        assert_eq!(rows.len(), 10_000);
        let mut repeated = Vec::new();
        refresh(&mut repeated, tick);
        assert_eq!(rows, repeated);
        repeated.reverse();
        sort(&mut repeated);
        sort(&mut rows);
        assert_eq!(rows, repeated);
        assert!(rows.windows(2).all(|pair| {
            let [a, b] = pair else { unreachable!() };
            a.cpu_basis_points > b.cpu_basis_points
                || (a.cpu_basis_points == b.cpu_basis_points && a.id < b.id)
        }));
        let mut pids: Vec<_> = rows.iter().map(|r| r.id.pid).collect();
        pids.sort_unstable();
        assert!(pids.into_iter().eq(100..10100));
        let (mut cpu, mut ram) = (Vec::new(), Vec::new());
        filter(&rows, &mut cpu, &mut ram);
        let pid = |phase: u32| 100 + (phase + 10000 - tick % 10000) % 10000;
        assert_eq!(
            cpu.iter().map(|id| id.pid).collect::<Vec<_>>(),
            [pid(0), pid(1)]
        );
        let mut expected: Vec<_> = (0..10)
            .flat_map(|block| (501..1000).map(move |offset| pid(block * 1000 + offset)))
            .collect();
        expected.sort_unstable();
        ram.sort_unstable();
        assert_eq!(ram.len(), 4990);
        assert!(ram.iter().map(|id| id.pid).eq(expected));
    }
}

#[test]
fn each_refresh_replaces_one_instance_and_preserves_every_other_identity() {
    let mut rows = Vec::new();
    for tick in [0, 1, 9999, 10000] {
        refresh(&mut rows, tick);
        rows.sort_unstable_by_key(|r| r.id);
        let old = rows.clone();
        refresh(&mut rows, tick + 1);
        rows.sort_unstable_by_key(|r| r.id);
        for (before, after) in old.iter().zip(&rows) {
            assert_eq!(before.id.pid, after.id.pid);
            let replaced = before.id.pid == 100 + tick % 10000;
            assert_eq!(after.id.created, before.id.created + u64::from(replaced));
            assert_ne!(before.ram_mb, after.ram_mb);
        }
    }
}
