use shanami_task_manager::{model::*, processes::*};
fn row(pid: u32, created: u64, cpu: f64) -> Row {
    Row {
        process: Process {
            id: Identity {
                pid,
                created_100ns: created,
            },
            name: "Editor.exe".into(),
            cpu_100ns: None,
            session: 2,
            working_set_bytes: Some(501_000_000),
        },
        cpu: Some(cpu),
        path: r"C:\Tools\Editor.exe".into(),
        publisher: "Example Inc".into(),
        group: Group::App,
    }
}
#[test]
fn search_covers_metadata_and_strict_boundaries() {
    let mut list = List::new(true);
    list.refresh(vec![row(135, 1, 10.), row(42, 2, 12.)]);
    for (input, n) in [
        ("EDITOR", 2),
        ("135", 1),
        ("example", 2),
        (r"c:\tools", 2),
        ("cpu>10", 1),
        ("ram>500mb", 2),
        ("ram>501MB", 0),
        ("42 cpu>11.5 ram>500mb", 1),
    ] {
        list.query = Query::parse(input).unwrap();
        list.rebuild();
        assert_eq!(list.visible.len(), n, "{input}");
    }
    for invalid in [
        "cpu>",
        "ram>50",
        "ram>mb",
        "ram>5gb",
        "cpu>=10",
        "cpu:10",
        "ram:500mb",
        "cpu>NaN",
        "cpu>-2",
        "cpu>1.1.2",
        "ram<20mb",
    ] {
        assert!(Query::parse(invalid).is_err(), "{invalid}");
    }
}
#[test]
fn sorting_keeps_process_identity_until_pid_is_reused() {
    for grouped in [true, false] {
        let mut list = List::new(grouped);
        list.sort = Column::Cpu;
        list.descending = true;
        list.refresh(vec![row(3, 1, 20.), row(4, 2, 10.)]);
        list.select(0);
        list.refresh(vec![row(3, 1, 5.), row(4, 2, 40.)]);
        assert_eq!(list.position(), Some(1));
        list.refresh(vec![row(3, 3, 5.), row(4, 2, 40.)]);
        assert_eq!(list.selected, None);
    }
}
#[test]
fn missing_values_are_never_zero_or_sorted_first() {
    let mut list = List::new(false);
    let mut missing = row(1, 1, 1.);
    missing.cpu = None;
    list.sort = Column::Cpu;
    list.refresh(vec![missing, row(2, 2, 0.)]);
    for desc in [true, false] {
        list.descending = desc;
        list.rebuild();
        assert_eq!(list.at(0).unwrap().process.id.pid, 2);
    }
    list.query = Query::parse("cpu>0").unwrap();
    list.rebuild();
    assert!(list.visible.is_empty());
}
