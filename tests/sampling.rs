use shanami_task_manager::sampling::*;
use std::{sync::mpsc, time::Duration};

const LIMIT: Duration = Duration::from_secs(3);

#[test]
fn hidden_columns_are_requested_only_for_filters_or_sorting() {
    let columns = Fields {
        cpu: true,
        ..Fields::default()
    };
    let filters = Fields {
        memory: true,
        path: true,
        ..Fields::default()
    };
    for page in [Page::Processes, Page::Details] {
        let d = Demand::for_page(page, columns, filters, vec![7]).unwrap();
        assert_eq!(d.fields(3), filters);
        assert_eq!(
            d.fields(7),
            Fields {
                cpu: true,
                ..filters
            }
        );
    }
    assert_eq!(
        Demand::for_page(Page::Settings, columns, filters, vec![]),
        None
    );
    for page in [
        Page::History,
        Page::Startup,
        Page::Performance,
        Page::Services,
    ] {
        let d = Demand::for_page(page, columns, filters, vec![7]).unwrap();
        assert_eq!(d.fields(7), Fields::default());
    }
}

#[test]
fn slow_result_cannot_replace_a_new_page_or_survive_hiding() {
    let (started, observed) = mpsc::channel();
    let (resume, gate) = mpsc::channel();
    let gate = std::sync::Arc::new(std::sync::Mutex::new(gate));
    let (ready, notified) = mpsc::channel();
    let sampler = Sampler::new(
        move || {
            let gate = gate.clone();
            let started = started.clone();
            move |d: &Demand, cancelled: &dyn Fn() -> bool| {
                started.send(d.clone()).unwrap();
                if *d == Demand::Performance {
                    gate.lock().unwrap().recv_timeout(LIMIT).unwrap();
                    assert!(cancelled());
                }
                d.clone()
            }
        },
        move || ready.send(()).unwrap(),
    )
    .unwrap();
    for next in [Some(Demand::History), None] {
        sampler.configure(Some(Demand::Performance), 100).unwrap();
        assert_eq!(observed.recv_timeout(LIMIT).unwrap(), Demand::Performance);
        sampler.configure(next.clone(), 100).unwrap();
        resume.send(()).unwrap();
        if let Some(d) = next {
            assert_eq!(observed.recv_timeout(LIMIT).unwrap(), d);
            notified.recv_timeout(LIMIT).unwrap();
            assert_eq!(sampler.take(), Some(d));
        }
        assert!(observed.recv_timeout(Duration::from_millis(220)).is_err());
        assert!(notified.try_recv().is_err());
        assert_eq!(sampler.take(), None);
    }
    sampler.configure(Some(Demand::Services), 1000).unwrap();
    assert_eq!(observed.recv_timeout(LIMIT).unwrap(), Demand::Services);
    notified.recv_timeout(LIMIT).unwrap();
    assert_eq!(sampler.take(), Some(Demand::Services));
}

#[test]
fn refresh_has_a_single_pending_result_and_validates_intervals() {
    let (tx, rx) = mpsc::channel();
    let sampler = Sampler::new(
        || {
            let mut count = 0;
            move |_: &Demand, _: &dyn Fn() -> bool| {
                count += 1;
                count
            }
        },
        move || {
            let _ = tx.send(());
        },
    )
    .unwrap();
    for ms in [0, 99, 1001] {
        assert!(sampler.configure(Some(Demand::Users), ms).is_err());
    }
    sampler.configure(Some(Demand::Users), 100).unwrap();
    for _ in 0..3 {
        rx.recv_timeout(LIMIT).unwrap();
    }
    assert!(sampler.take().unwrap() >= 3);
    assert_eq!(sampler.take(), None);
    sampler.configure(None, 100).unwrap();
    assert_eq!(sampler.take(), None);
}
#[test]
fn page_resources_are_released_on_hide_and_rebuilt_on_resume() {
    struct Resource(mpsc::Sender<usize>, usize);
    impl Drop for Resource {
        fn drop(&mut self) {
            self.0.send(self.1).unwrap();
        }
    }
    let (closed, releases) = mpsc::channel();
    let (tx, rx) = mpsc::channel();
    let mut serial = 0;
    let sampler = Sampler::new(
        move || {
            serial += 1;
            let resource = Resource(closed.clone(), serial);
            move |_: &Demand, _: &dyn Fn() -> bool| {
                let _keep = &resource;
                resource.1
            }
        },
        move || tx.send(()).unwrap(),
    )
    .unwrap();
    let sample = |d| {
        sampler.configure(Some(d), 1000).unwrap();
        rx.recv_timeout(LIMIT).unwrap();
        sampler.take().unwrap()
    };
    assert_eq!(sample(Demand::Performance), 1);
    assert_eq!(sample(Demand::Performance), 1);
    sampler.configure(None, 1000).unwrap();
    assert_eq!(releases.recv_timeout(LIMIT).unwrap(), 1);
    assert_eq!(sample(Demand::Performance), 2);
    assert_eq!(sample(Demand::Users), 3);
    assert_eq!(releases.recv_timeout(LIMIT).unwrap(), 2);
    sampler.configure(None, 1000).unwrap();
    assert_eq!(sample(Demand::Users), 4);
    assert_eq!(releases.recv_timeout(LIMIT).unwrap(), 3);
    drop(sampler);
    assert_eq!(releases.recv_timeout(LIMIT).unwrap(), 4);
}
