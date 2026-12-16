#[cfg(not(all(target_os = "windows", target_arch = "x86_64")))]
compile_error!("Shanami requires Windows x64");

pub const ROWS: usize = 10_000;

use std::time::Duration;

pub struct Schedule {
    period: Duration,
    slots: u32,
    next: u32,
}

impl Schedule {
    pub fn new(ms: u64, seconds: u64) -> Self {
        assert!(matches!(ms, 100 | 1000) && seconds > 0);
        let slots =
            u32::try_from(u128::from(seconds) * (1000 / ms) as u128).expect("Too many intervals");
        Self {
            period: Duration::from_millis(ms),
            slots,
            next: 0,
        }
    }

    pub fn deadline(&self) -> Option<Duration> {
        (self.next < self.slots).then(|| self.period * self.next)
    }

    // Skip stale intervals even if the scheduler woke us after the entire run.
    pub fn take(&mut self, elapsed: Duration) -> (Option<u32>, u32) {
        let current = (elapsed.as_nanos() / self.period.as_nanos()).min(self.slots.into()) as u32;
        assert!(current >= self.next);
        let skipped = current - self.next;
        self.next = current;
        if current == self.slots {
            return (None, skipped);
        }
        self.next += 1;
        (Some(current), skipped)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub struct Instance {
    pub pid: u32,
    pub created: u64,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Row {
    pub id: Instance,
    pub cpu_basis_points: u16,
    pub ram_mb: u16,
}

pub fn refresh(rows: &mut Vec<Row>, tick: u32) {
    rows.clear();
    for index in 0..ROWS as u32 {
        // A coprime stride changes input order without duplicating a slot.
        let slot = (index * 7919 + tick % ROWS as u32) % ROWS as u32;
        let phase = (slot + tick % ROWS as u32) % ROWS as u32;
        let created = (u64::from(tick) + (ROWS as u64 - 1 - u64::from(slot))) / ROWS as u64;
        rows.push(Row {
            id: Instance {
                pid: slot + 100,
                created,
            },
            cpu_basis_points: match phase {
                0 => 1500,
                1 => 1001,
                2 => 1000,
                3..=6002 => 1,
                _ => 0,
            },
            ram_mb: (phase % 1000) as u16,
        });
    }
}

pub fn sort(rows: &mut [Row]) {
    rows.sort_unstable_by_key(|row| (std::cmp::Reverse(row.cpu_basis_points), row.id));
}

pub fn filter(rows: &[Row], cpu: &mut Vec<Instance>, ram: &mut Vec<Instance>) {
    cpu.clear();
    ram.clear();
    for row in rows {
        if row.cpu_basis_points > 1000 {
            cpu.push(row.id);
        }
        if row.ram_mb > 500 {
            ram.push(row.id);
        }
    }
}
