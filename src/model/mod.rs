use std::time::Instant;

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, Ord, PartialOrd)]
pub struct Identity {
    pub pid: u32,
    pub created_100ns: u64,
}

#[derive(Clone, Debug)]
pub struct Process {
    pub id: Identity,
    pub name: String,
    pub session: u32,
    pub cpu_100ns: Option<u64>,
    pub working_set_bytes: Option<u64>,
}

pub struct Snapshot {
    pub at: Instant,
    pub processes: Vec<Process>,
}
