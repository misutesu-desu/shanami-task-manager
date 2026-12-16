use super::*;

#[test]
fn render_locales_and_themes() -> Result<()> {
    unsafe {
        let h = CreateWindowExW(
            Default::default(),
            w!("STATIC"),
            None,
            WS_POPUP,
            0,
            0,
            1280,
            830,
            None,
            None,
            None,
            None,
        )?;
        let edit = CreateWindowExW(
            Default::default(),
            w!("EDIT"),
            None,
            WS_CHILD,
            0,
            0,
            10,
            10,
            Some(h),
            None,
            None,
            None,
        )?;
        let mut app = App::create(h, edit, settings::Prefs::parse("", 96))?;
        app.layout();
        for (dpi, height) in [(96, -14), (144, -21), (192, -28)] {
            app.resize_search_font(dpi);
            let mut font = LOGFONTW::default();
            let size = size_of::<LOGFONTW>() as i32;
            assert_eq!(
                GetObjectW(app.font.into(), size, Some((&raw mut font).cast())),
                size
            );
            assert_eq!(font.lfHeight, height);
            assert_eq!(
                SendMessageW(edit, WM_GETFONT, None, None).0,
                app.font.0 as isize
            );
        }
        app.resize_search_font(GetDpiForWindow(h) as i32);
        app.height = 140 + 32 * 5 + 27;
        app.scroll = 3;
        assert_eq!(app.row_at(123), None);
        assert_eq!(app.row_at(124), Some(3));
        assert_eq!(app.row_at(124 + 32 * 5 - 1), Some(7));
        assert_eq!(app.row_at(124 + 32 * 5), None);
        app.error = "error".into();
        assert_eq!(app.row_at(124 + 32 * 4), None);
        app.error.clear();
        app.scroll = 0;
        app.layout();
        let mut source = ProcessSource::default();
        let counters = Counters::start();
        app.graph.push_back(counters.read());
        let history = shanami_task_manager::windows::history::read(&|| false);
        app.graph.push_back(counters.read());
        for turkish in [true, false] {
            TEST_LANG.set(Some(turkish));
            assert_eq!(names()[0], if turkish { "İşlemler" } else { "Processes" });
            for (index, page) in PAGES.into_iter().enumerate() {
                app.page = index;
                app.error.clear();
                match page {
                    Page::Processes | Page::Details => {
                        let l = app.list_mut();
                        let d =
                            Demand::for_page(page, l.fields(), l.query.required(l.sort), vec![])
                                .unwrap();
                        l.refresh(source.read(&d, &|| false)?);
                        assert!(!l.visible.is_empty());
                    }
                    Page::Performance => assert!(app.graph.back().unwrap().values[1].is_some()),
                    Page::History => match &history {
                        Ok(g) => app.grid = pages::usage_grid(g),
                        Err(e) => app.error = e.to_string(),
                    },
                    Page::Users => {
                        app.grid = pages::users(&source.read(&Demand::Users, &|| false)?)?
                    }
                    Page::Services => {
                        app.grid = pages::service_grid()?;
                        assert_eq!(app.grid.operations.len(), app.grid.rows.len());
                        let mut next = pages::Grid {
                            rows: app.grid.rows.iter().rev().cloned().collect(),
                            ..Default::default()
                        };
                        assert!(!next.rows.is_empty());
                        assert_eq!(
                            app.grid.reselect(&next, index, Some(0)),
                            Some(next.rows.len() - 1)
                        );
                        next.rows.pop();
                        assert_eq!(app.grid.reselect(&next, index, Some(0)), None);
                    }
                    Page::Startup => app.grid = pages::startup_grid()?,
                    Page::Settings => {
                        app.move_selection(0x24);
                        app.move_selection(0x28);
                        assert_eq!(app.focus_row, Some(1));
                        let before = app.confirm;
                        app.setting(app.focus_row.unwrap());
                        assert_ne!(before, app.confirm);
                        app.move_selection(0x23);
                        assert_eq!(app.focus_row, Some(5));
                        app.login = shanami_task_manager::windows::startup::at_login().ok()
                    }
                }
                for dark in [true, false] {
                    app.dark = dark;
                    app.paint()?;
                    assert_eq!(app.canvas.as_ref().unwrap().dark, dark);
                }
                if app.processes() {
                    let (offset, id) = app
                        .painted
                        .iter()
                        .enumerate()
                        .find_map(|(i, row)| match row {
                            PaintedRow::Process(id) => Some((i, *id)),
                            _ => None,
                        })
                        .unwrap();
                    let y = 124 + offset as i32 * 32;
                    let last = app.slots().len() - 1;
                    let mut point = app.menu_anchor(last).unwrap();
                    assert!(ScreenToClient(h, &mut point).as_bool());
                    assert_eq!(app.scroll, app.limit());
                    assert_eq!(
                        app.row_at((point.y as f32 / app.scale).round() as i32),
                        Some(last)
                    );
                    app.menu_anchor(0).unwrap();
                    assert_eq!(app.scroll, 0);
                    app.list_mut().visible.reverse();
                    app.click(240, y, false);
                    assert_eq!(app.list().selected, Some(id));
                    let index = app.list().visible[app.list().position().unwrap()];
                    app.list_mut().rows[index].process.id.created_100ns += 1;
                    app.click(240, y, false);
                    assert_eq!(app.list().selected, None);
                    app.list_mut().select(0);
                    assert!(app.list().selected.is_some());
                    app.apply_filter("ram>oops");
                    assert!(app.filter_error.is_some());
                    assert!(app.list().visible.is_empty());
                    assert!(app.painted.is_empty());
                    assert!(app.list().selected.is_none());
                    app.paused = true;
                    app.apply_filter("");
                    assert!(app.filter_error.is_none());
                    app.paused = false;
                } else if page == Page::Services {
                    app.grid.rows.reverse();
                    app.grid_click(124, false);
                    assert_eq!(app.focus_row, Some(app.grid.rows.len() - 1));
                    app.grid.rows.pop();
                    app.grid_click(124, false);
                    assert_eq!(app.focus_row, None);
                }
            }
        }
        let (tx, rx) = std::sync::mpsc::channel();
        app.pending = Some(pages::Pending {
            result: rx,
            service: true,
            exit_after_success: false,
        });
        app.setting(5);
        app.complete();
        assert!(app.pending.as_ref().unwrap().exit_after_success);
        tx.send(Err(io::ErrorKind::PermissionDenied.into()))
            .unwrap();
        app.complete();
        assert!(app.pending.is_none());
        assert_eq!(app.error, "Access denied");
        let mut msg = MSG::default();
        assert!(!PeekMessageW(&mut msg, None, WM_QUIT, WM_QUIT, PM_REMOVE).as_bool());
        let (tx, rx) = std::sync::mpsc::channel();
        app.pending = Some(pages::Pending {
            result: rx,
            service: true,
            exit_after_success: false,
        });
        app.setting(5);
        tx.send(Ok(String::new())).unwrap();
        app.complete();
        assert!(PeekMessageW(&mut msg, None, WM_QUIT, WM_QUIT, PM_REMOVE).as_bool());
        assert_eq!(msg.message, WM_QUIT);
        drop(app);
        DestroyWindow(h)?;
    }
    Ok(())
}
