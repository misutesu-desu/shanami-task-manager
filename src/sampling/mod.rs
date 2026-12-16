use std::{
    sync::{Arc, Condvar, Mutex},
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Page {
    Processes,
    Performance,
    History,
    Startup,
    Users,
    Details,
    Services,
    Settings,
}

#[derive(Default, Clone, Copy, Debug, Eq, PartialEq)]
pub struct Fields {
    pub cpu: bool,
    pub memory: bool,
    pub path: bool,
    pub publisher: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Demand {
    List {
        page: Page,
        columns: Fields,
        required: Fields,
        visible: Vec<u32>,
    },
    Performance,
    History,
    Startup,
    Users,
    Services,
}

impl Demand {
    fn page(&self) -> Page {
        match self {
            Self::List { page, .. } => *page,
            Self::Performance => Page::Performance,
            Self::History => Page::History,
            Self::Startup => Page::Startup,
            Self::Users => Page::Users,
            Self::Services => Page::Services,
        }
    }
    pub fn for_page(
        page: Page,
        columns: Fields,
        required: Fields,
        visible: Vec<u32>,
    ) -> Option<Self> {
        Some(match page {
            Page::Processes | Page::Details => Self::List {
                page,
                columns,
                required,
                visible,
            },
            Page::Performance => Self::Performance,
            Page::History => Self::History,
            Page::Startup => Self::Startup,
            Page::Users => Self::Users,
            Page::Services => Self::Services,
            Page::Settings => return None,
        })
    }

    pub fn fields(&self, pid: u32) -> Fields {
        match self {
            Self::List {
                columns,
                required,
                visible,
                ..
            } => {
                let show = visible.is_empty() || visible.contains(&pid);
                Fields {
                    cpu: required.cpu || show && columns.cpu,
                    memory: required.memory || show && columns.memory,
                    path: required.path || show && columns.path,
                    publisher: required.publisher || show && columns.publisher,
                }
            }
            Self::Users => Fields {
                cpu: true,
                memory: true,
                ..Fields::default()
            },
            _ => Fields::default(),
        }
    }
}

struct State<T> {
    generation: u64,
    lifetime: u64,
    request: Option<Demand>,
    period: Duration,
    latest: Option<T>,
    stop: bool,
}

struct Shared<T> {
    state: Mutex<State<T>>,
    wake: Condvar,
}

pub struct Sampler<T> {
    shared: Arc<Shared<T>>,
    worker: Option<JoinHandle<()>>,
}

impl<T: Send + 'static> Sampler<T> {
    pub fn new<F, S, N>(mut factory: F, notify: N) -> std::io::Result<Self>
    where
        F: FnMut() -> S + Send + 'static,
        S: FnMut(&Demand, &dyn Fn() -> bool) -> T + 'static,
        N: Fn() + Send + 'static,
    {
        let shared = Arc::new(Shared {
            state: Mutex::new(State {
                generation: 0,
                lifetime: 0,
                request: None,
                period: Duration::from_secs(1),
                latest: None,
                stop: false,
            }),
            wake: Condvar::new(),
        });
        let inner = Arc::clone(&shared);
        let worker = thread::Builder::new()
            .name("sampling".into())
            .spawn(move || {
                crate::collect::prefer_local_sampling();
                let mut reader = None;
                let mut lifetime = 0;
                let mut state = inner.state.lock().unwrap();
                let mut scheduled = None;
                loop {
                    if state.stop {
                        break;
                    }
                    if lifetime != state.lifetime {
                        lifetime = state.lifetime;
                        drop(state);
                        drop(reader.take());
                        state = inner.state.lock().unwrap();
                        continue;
                    }
                    let Some(request) = state.request.clone() else {
                        state = inner.wake.wait(state).unwrap();
                        continue;
                    };
                    let generation = state.generation;
                    let due = scheduled
                        .filter(|(g, _)| *g == generation)
                        .map_or_else(Instant::now, |(_, deadline)| deadline)
                        + state.period;
                    drop(state);
                    let cancelled = || {
                        let s = inner.state.lock().unwrap();
                        s.stop || generation != s.generation
                    };
                    let read = reader.get_or_insert_with(&mut factory);
                    if cancelled() {
                        state = inner.state.lock().unwrap();
                        continue;
                    }
                    let result = read(&request, &cancelled);
                    state = inner.state.lock().unwrap();
                    if state.stop || generation != state.generation {
                        continue;
                    }
                    state.latest = Some(result);
                    drop(state);
                    notify();
                    state = inner.state.lock().unwrap();
                    let once = matches!(request, Demand::History | Demand::Startup);
                    let now = Instant::now();
                    let due = if due <= now { now + state.period } else { due };
                    scheduled = Some((generation, due));
                    let remaining = due.duration_since(now);
                    let unchanged = |s: &mut State<T>| !s.stop && generation == s.generation;
                    state = if once {
                        inner.wake.wait_while(state, unchanged).unwrap()
                    } else {
                        inner
                            .wake
                            .wait_timeout_while(state, remaining, unchanged)
                            .unwrap()
                            .0
                    };
                }
            })?;
        Ok(Self {
            shared,
            worker: Some(worker),
        })
    }

    pub fn configure(&self, request: Option<Demand>, interval_ms: u32) -> std::io::Result<()> {
        if !(100..=1000).contains(&interval_ms) {
            return Err(std::io::ErrorKind::InvalidInput.into());
        }
        let mut state = self.shared.state.lock().unwrap();
        // Preserve a hide/show boundary even when both arrive during the same read.
        if state.request.as_ref().map(Demand::page) != request.as_ref().map(Demand::page) {
            state.lifetime = state.lifetime.wrapping_add(1);
        }
        state.generation = state.generation.wrapping_add(1);
        state.latest = None;
        state.request = request;
        state.period = Duration::from_millis(interval_ms.into());
        self.shared.wake.notify_one();
        Ok(())
    }

    pub fn take(&self) -> Option<T> {
        self.shared.state.lock().unwrap().latest.take()
    }
}

impl<T> Drop for Sampler<T> {
    fn drop(&mut self) {
        self.shared.state.lock().unwrap().stop = true;
        self.shared.wake.notify_one();
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}
