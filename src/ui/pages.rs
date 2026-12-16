use super::*;
use shanami_task_manager::windows::{services::*, sessions::*, startup};
pub(super) struct Pending {
    pub(super) result: std::sync::mpsc::Receiver<io::Result<String>>,
    pub(super) service: bool,
    pub(super) exit_after_success: bool,
}

#[derive(Default)]
pub struct Grid {
    pub headers: Vec<(&'static str, i32)>,
    pub rows: Vec<Vec<String>>,
    pub note: String,
    pub startup: Vec<startup::Entry>,
    pub operations: Vec<&'static [Operation]>,
}
impl Grid {
    pub fn reselect(&self, next: &Self, page: usize, index: Option<usize>) -> Option<usize> {
        let i = index?;
        if page == 3 {
            let old = self.startup.get(i)?;
            return next.startup.iter().position(|e| {
                e.name == old.name
                    && e.source == old.source
                    && e.user == old.user
                    && e.command == old.command
            });
        }
        let old = self.rows.get(i)?;
        let key = usize::from(page == 4);
        next.rows
            .iter()
            .position(|r| r.get(key) == old.get(key) && (page != 4 || r.first() == old.first()))
    }
}
pub fn users(rows: &[Row]) -> io::Result<Grid> {
    let mut grid = Grid {
        headers: vec![
            (tr("Kullanıcı", "User"), 28),
            (tr("Oturum", "Session"), 12),
            (tr("Durum", "State"), 18),
            (tr("İşlemler", "Processes"), 14),
            ("CPU", 12),
            (tr("Bellek", "Memory"), 16),
        ],
        ..Grid::default()
    };
    for s in sessions(rows)? {
        if s.partial_cpu || s.partial_memory {
            grid.note = tr(
                "* Yalnızca verisi alınabilen işlemlerin toplamı",
                "* Total for processes with available data only",
            )
            .into();
        }
        let display = |value, unit, partial: bool| {
            let mut text = table::value(value, unit);
            if partial {
                text.push('*');
            }
            text
        };
        grid.rows.push(vec![
            s.name,
            s.id.to_string(),
            if s.active {
                tr("Etkin", "Active")
            } else {
                tr("Etkin değil", "Inactive")
            }
            .into(),
            s.count.to_string(),
            display(s.cpu, "%", s.partial_cpu),
            display(s.bytes.map(|v| v as f64 / 1e6), "MB", s.partial_memory),
        ]);
    }
    Ok(grid)
}
pub fn service_grid() -> io::Result<Grid> {
    let mut grid = Grid {
        headers: vec![
            (tr("Ad", "Name"), 26),
            (tr("Açıklama", "Description"), 44),
            ("PID", 11),
            (tr("Durum", "Status"), 19),
        ],
        note: tr(
            "Hizmet eylemleri için sağ tıklayın",
            "Right-click a service for actions",
        )
        .into(),
        ..Grid::default()
    };
    for s in services()? {
        grid.operations.push(s.operations);
        let status = match s.state {
            1 => tr("Durduruldu", "Stopped"),
            2 => tr("Başlatılıyor", "Starting"),
            3 => tr("Durduruluyor", "Stopping"),
            4 => tr("Çalışıyor", "Running"),
            5 => tr("Sürdürülüyor", "Resuming"),
            6 => tr("Duraklatılıyor", "Pausing"),
            7 => tr("Duraklatıldı", "Paused"),
            _ => "—",
        };
        grid.rows.push(vec![
            s.name,
            s.display,
            if s.pid == 0 {
                "—".into()
            } else {
                s.pid.to_string()
            },
            status.into(),
        ]);
    }
    Ok(grid)
}
impl App {
    pub fn paint_grid(&self, c: &Canvas, painted: &mut Vec<PaintedRow>) {
        let g = &self.grid;
        c.label([226, 53, self.width - 255, 25], &g.note, 1, c.sub);
        c.fill([220, 84, self.width - 240, self.height - 100], c.card, 9.);
        if let Some(index) = self.focus_row.and_then(|i| i.checked_sub(self.scroll)) {
            let y = 124 + index as i32 * 32;
            if index < self.visible_rows() {
                c.fill([225, y, self.width - 252, 32], c.active, 4.);
                c.fill([225, y + 6, 3, 20], c.accent, 1.);
            }
        }
        let mut x = 235;
        for (i, (name, weight)) in g.headers.iter().enumerate() {
            let width = (self.width - 266) * weight / 100;
            c.label([x, 84, width - 10, 40], name, 2, c.sub);
            for (j, row) in g.rows.iter().skip(self.scroll).enumerate() {
                let y = 124 + j as i32 * 32;
                if j >= self.visible_rows() {
                    break;
                }
                if i == 0 {
                    match self.page {
                        3 => painted.push(PaintedRow::Startup(g.startup[self.scroll + j].clone())),
                        6 => painted.push(PaintedRow::Service(row[0].clone())),
                        _ => (),
                    }
                }
                c.label([x, y, width - 10, 32], &row[i], 1, c.ink);
            }
            x += width;
        }
        c.fill([221, 123, self.width - 242, 1], c.line, 0.);
        self.paint_scroll(c, g.rows.len());
        if g.rows.is_empty() && self.error.is_empty() {
            c.label(
                [236, 142, self.width - 280, 40],
                if g.headers.is_empty() {
                    tr("Okunuyor…", "Loading…")
                } else {
                    tr("Kayıt bulunamadı", "No records found")
                },
                0,
                c.sub,
            );
        }
    }
    pub fn grid_click(&mut self, y: i32, right: bool) {
        let Some(i) = self.row_at(y) else {
            return;
        };
        self.focus_row = match (self.page, self.painted.get(i - self.scroll)) {
            (3, Some(PaintedRow::Startup(entry))) => self
                .grid
                .startup
                .iter()
                .position(|current| current == entry),
            (6, Some(PaintedRow::Service(name))) => self
                .grid
                .rows
                .iter()
                .position(|current| current.first() == Some(name)),
            (3 | 6, _) => None,
            _ => (i < self.grid.rows.len()).then_some(i),
        };
        if right && let Some(index) = self.focus_row {
            self.grid_menu(index, None)
        }
    }
    pub fn grid_menu(&mut self, i: usize, anchor: Option<POINT>) {
        let Some(row) = self.grid.rows.get(i) else {
            return;
        };
        if self.page == 3
            && let Some(item) = self.grid.startup.get(i).cloned()
            && let Some(enabled) = item.enabled
        {
            let label = if enabled {
                tr("Devre dışı bırak", "Disable")
            } else {
                tr("Etkinleştir", "Enable")
            };
            if table::menu(self.hwnd, &[label], 0, anchor) == 1 {
                self.background(move || item.toggle().map(|_| String::new()));
            }
        } else if self.page == 6 {
            let name = row[0].clone();
            let Some(&options) = self.grid.operations.get(i) else {
                return;
            };
            if options.is_empty() {
                self.error = tr(
                    "Bu hizmetin mevcut durumunda kullanılabilir eylem yok.",
                    "No actions available in the current service state.",
                )
                .into();
                return;
            }
            let labels: Vec<_> = options
                .iter()
                .map(|op| match op {
                    Operation::Start => tr("Başlat", "Start"),
                    Operation::Stop => tr("Durdur", "Stop"),
                    Operation::Restart => tr("Yeniden başlat", "Restart"),
                })
                .collect();
            let id = table::menu(self.hwnd, &labels, 0, anchor);
            let Some(&op) = id.checked_sub(1).and_then(|index| options.get(index)) else {
                return;
            };
            self.background(move || change(&name, op).map(|_| String::new()));
        }
    }
    pub fn exit(&mut self) {
        if let Some(pending) = self.pending.as_mut()
            && pending.service
        {
            pending.exit_after_success = true;
            self.error = tr(
                "Hizmet işlemi tamamlanınca çıkılacak.",
                "Shanami will exit when the service operation finishes.",
            )
            .into();
            return;
        }
        unsafe {
            PostQuitMessage(0);
        }
    }
    pub fn background(&mut self, job: impl FnOnce() -> io::Result<String> + Send + 'static) {
        if self.pending.is_some() {
            self.error = tr(
                "Önceki işlem sürüyor.",
                "Previous operation still in progress.",
            )
            .into();
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        self.pending = Some(Pending {
            result: rx,
            service: self.page == 6,
            exit_after_success: false,
        });
        let raw = self.hwnd.0 as usize;
        self.error = tr("İşlem sürüyor…", "Working…").into();
        std::thread::spawn(move || {
            let _ = tx.send(job());
            unsafe {
                let _ = PostMessageW(Some(HWND(raw as *mut _)), WM_APP + 3, WPARAM(0), LPARAM(0));
            }
        });
    }
    pub fn complete(&mut self) {
        if let Some(pending) = self.pending.as_ref() {
            let result = match pending.result.try_recv() {
                Ok(result) => result,
                Err(std::sync::mpsc::TryRecvError::Empty) => return,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => Err(io::Error::other(tr(
                    "İşlem kesildi.",
                    "Operation interrupted.",
                ))),
            };
            let exit = pending.exit_after_success && result.is_ok();
            self.pending = None;
            if exit {
                self.exit();
                return;
            }
            self.error = result.unwrap_or_else(|e| {
                if e.kind() == io::ErrorKind::PermissionDenied {
                    tr("Erişim reddedildi", "Access denied").into()
                } else {
                    e.to_string()
                }
            });
            self.request();
            redraw(self.hwnd);
        }
    }
}

pub fn history(cancel: &dyn Fn() -> bool) -> io::Result<Grid> {
    let h = shanami_task_manager::windows::history::read(cancel).map_err(|e| {
        io::Error::new(
            e.kind(),
            format!(
                "{} ({e})",
                tr(
                    "Windows geçmişi okunamadı. Yönetici yetkisi gerekebilir.",
                    "Windows history unavailable. Administrator access may be required."
                )
            ),
        )
    })?;
    Ok(usage_grid(&h))
}
pub fn usage_grid(h: &shanami_task_manager::windows::history::History) -> Grid {
    let mut grid = Grid {
        headers: vec![
            (tr("Uygulama", "App"), 45),
            (tr("Süre", "Duration"), 15),
            (tr("CPU enerjisi", "CPU energy"), 19),
            (tr("Toplam enerji", "Total energy"), 21),
        ],
        note: if h.start.is_empty() {
            String::new()
        } else {
            format!(
                "{} – {}    ·    {}",
                h.start,
                h.end,
                tr("SRUM enerji sayaçları (ham)", "SRUM energy counters (raw)")
            )
        },
        ..Grid::default()
    };
    let number = |v: Option<u64>| v.map_or_else(|| "—".into(), |n| n.to_string());
    for row in &h.entries {
        let name = row.name.rsplit('\\').next().unwrap_or(&row.name);
        let time = row.duration.map_or_else(
            || "—".into(),
            |ms| {
                format!(
                    "{}:{:02}:{:02}",
                    ms / 3600000,
                    ms / 60000 % 60,
                    ms / 1000 % 60
                )
            },
        );
        grid.rows
            .push(vec![name.into(), time, number(row.cpu), number(row.total)]);
    }
    grid
}

pub fn startup_grid() -> io::Result<Grid> {
    let mut g = Grid {
        headers: vec![
            (tr("Uygulama", "App"), 32),
            (tr("Durum", "Status"), 20),
            (tr("Kapsam", "Scope"), 16),
            (tr("Komut", "Command"), 32),
        ],
        note: tr(
            "Durumu değiştirmek için sağ tıklayın",
            "Right-click to change status",
        )
        .into(),
        startup: startup::entries()?,
        ..Grid::default()
    };
    for e in &g.startup {
        let status = match e.enabled {
            Some(true) => tr("Etkin", "Enabled"),
            Some(false) => tr("Devre dışı", "Disabled"),
            None => tr("Bilinmiyor", "Unknown"),
        };
        g.rows.push(vec![
            e.name.clone(),
            status.into(),
            if e.user {
                tr("Kullanıcı", "User")
            } else {
                tr("Sistem", "System")
            }
            .into(),
            e.command.clone(),
        ]);
    }
    Ok(g)
}
