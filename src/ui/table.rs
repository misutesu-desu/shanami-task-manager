use super::*;
fn headers() -> [&'static str; 6] {
    [
        tr("Ad", "Name"),
        "PID",
        "CPU",
        tr("Bellek", "Memory"),
        tr("Yayıncı", "Publisher"),
        tr("Dosya yolu", "File path"),
    ]
}
pub fn menu(hwnd: HWND, items: &[&str], checks: u8, anchor: Option<POINT>) -> usize {
    unsafe {
        let Ok(menu) = CreatePopupMenu() else {
            return 0;
        };
        for (i, s) in items.iter().enumerate() {
            let _ = AppendMenuW(
                menu,
                if checks & (1 << i) != 0 {
                    MF_CHECKED
                } else {
                    MF_STRING
                },
                i + 1,
                PCWSTR(wide(s).as_ptr()),
            );
        }
        let mut p = anchor.unwrap_or_default();
        if anchor.is_none() {
            let _ = GetCursorPos(&mut p);
        }
        let id = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_RIGHTBUTTON,
            p.x,
            p.y,
            None,
            hwnd,
            None,
        );
        let _ = DestroyMenu(menu);
        id.0 as usize
    }
}
pub fn value(v: Option<f64>, unit: &str) -> String {
    v.map_or_else(|| "—".into(), |n| format!("{n:.1} {unit}"))
}
struct ScrollBar {
    height: i32,
    top: i32,
    size: i32,
}
impl ScrollBar {
    fn new(visible: usize, rows: usize, scroll: usize) -> Option<Self> {
        if visible == 0 || rows <= visible {
            return None;
        }
        let max = rows - visible;
        let height = visible as i32 * 32 - 8;
        let size = ((height as usize * visible / rows) as i32)
            .max(25)
            .min(height - 1);
        let top = 128 + ((height - size) as usize * scroll.min(max) / max) as i32;
        Some(Self { height, top, size })
    }
    fn position(&self, top: i32, max: usize) -> usize {
        let travel = self.height - self.size;
        let pixels = (top - 128).clamp(0, travel) as usize;
        (pixels * max + travel as usize / 2) / travel as usize
    }
}
#[test]
fn scroll_track_bounds() {
    assert!(ScrollBar::new(0, 100, 0).is_none());
    assert!(ScrollBar::new(10, 10, 0).is_none());
    for visible in [1, 5, 24] {
        let bar = ScrollBar::new(visible, 10000, 10000).unwrap();
        let max = 10000 - visible;
        assert_eq!(bar.top + bar.size, 128 + bar.height);
        assert_eq!(bar.position(bar.top, max), max);
        assert_eq!(bar.position(-500, max), 0);
        assert_eq!(bar.position(5000, max), max);
    }
}
impl App {
    fn columns(&self) -> Vec<(usize, i32, i32)> {
        let weight = [32, 11, 12, 16, 21, 30];
        let active = |i: &usize| self.list().columns & (1 << i) != 0;
        let total: i32 = (0..6).filter(active).map(|i| weight[i]).sum();
        let mut x = 225;
        (0..6)
            .filter(active)
            .map(|i| {
                let w = (self.width - 252) * weight[i] / total;
                let col = (i, x, w);
                x += w;
                col
            })
            .collect()
    }
    pub(super) fn slots(&self) -> Vec<Option<usize>> {
        let l = self.list();
        let mut out = Vec::with_capacity(l.visible.len() + 3);
        let mut last = None;
        for (i, n) in l.visible.iter().enumerate() {
            let group = l.rows[*n].group;
            if l.grouped && last != Some(group) {
                out.push(None);
                last = Some(group)
            }
            out.push(Some(i));
        }
        out
    }
    pub(super) fn visible_rows(&self) -> usize {
        let bottom = if self.error.is_empty() && self.filter_error.is_none() {
            16
        } else {
            44
        };
        ((self.height - bottom - 124) / 32).max(0) as usize
    }
    pub(super) fn row_at(&self, y: i32) -> Option<usize> {
        if y < 124 {
            return None;
        }
        let offset = ((y - 124) / 32) as usize;
        (offset < self.visible_rows()).then_some(self.scroll + offset)
    }
    pub fn limit(&self) -> usize {
        (if self.processes() {
            self.slots().len()
        } else {
            self.grid.rows.len()
        })
        .saturating_sub(self.visible_rows())
    }
    pub fn paint_list(&self, c: &Canvas, painted: &mut Vec<PaintedRow>) {
        let l = self.list();
        let columns = self.columns();
        c.label(
            [225, 53, 300, 23],
            &format!("{} / {}", l.visible.len(), l.rows.len()),
            1,
            c.sub,
        );
        c.fill([220, 84, self.width - 240, self.height - 100], c.card, 9.);
        for &(i, x, w) in &columns {
            let selected = l.sort == COLUMNS[i];
            let suffix = if !selected {
                ""
            } else if l.descending {
                "  ↓"
            } else {
                "  ↑"
            };
            c.label(
                [x + 9, 84, w - 10, 40],
                &format!("{}{suffix}", headers()[i]),
                2,
                if selected { c.accent } else { c.sub },
            );
        }
        c.fill([221, 123, self.width - 242, 1], c.line, 0.);
        let slots = self.slots();
        for (j, slot) in slots.iter().enumerate().skip(self.scroll) {
            let y = 124 + (j - self.scroll) as i32 * 32;
            if j - self.scroll >= self.visible_rows() {
                break;
            }
            let Some(index) = slot else {
                painted.push(PaintedRow::Group);
                if let Some(r) = slots.get(j + 1).and_then(|n| l.at((*n)?)) {
                    let name = match r.group {
                        Group::App => tr("Uygulamalar", "Apps"),
                        Group::Background => tr("Arka plan işlemleri", "Background processes"),
                        Group::Windows => tr("Windows işlemleri", "Windows processes"),
                    };
                    c.label([234, y, 380, 32], name, 2, c.accent);
                }
                continue;
            };
            let Some(r) = l.at(*index) else { break };
            painted.push(PaintedRow::Process(r.process.id));
            let selected = l.selected == Some(r.process.id);
            if selected {
                c.fill([225, y, self.width - 252, 32], c.active, 4.);
                c.fill([225, y + 6, 3, 20], c.accent, 1.);
            }
            let mb = r.process.working_set_bytes.map(|n| n as f64 / 1e6);
            for &(i, x, w) in &columns {
                let heat = match i {
                    2 => r.cpu.map(|v| v / 50.),
                    3 => mb.map(|v| v / 1500.),
                    _ => None,
                };
                if let Some(t) = heat {
                    c.fill(
                        [x, y, w - 1, 31],
                        blend(
                            if selected { c.active } else { c.card },
                            c.accent,
                            0.045 + 0.38 * t.clamp(0., 1.).sqrt() as f32,
                        ),
                        0.,
                    );
                }
                let label = match i {
                    0 => r.process.name.clone(),
                    1 => r.process.id.pid.to_string(),
                    2 => value(r.cpu, "%"),
                    3 => value(mb, "MB"),
                    4 => r.publisher.clone(),
                    _ => r.path.clone(),
                };
                c.label(
                    [x + 9, y, w - 13, 32],
                    if label.is_empty() { "—" } else { &label },
                    if i == 0 { 0 } else { 1 },
                    c.ink,
                );
            }
        }
        if l.visible.is_empty() && !l.rows.is_empty() && self.error.is_empty() {
            c.label(
                [236, 142, self.width - 280, 40],
                tr("Filtreyle eşleşen işlem yok", "No matching processes"),
                0,
                c.sub,
            );
        }
        self.paint_scroll(c, slots.len());
    }
    pub(super) fn paint_scroll(&self, c: &Canvas, rows: usize) {
        if let Some(bar) = ScrollBar::new(self.visible_rows(), rows, self.scroll) {
            c.fill([self.width - 26, bar.top, 4, bar.size], c.sub, 2.);
        }
    }
    pub(super) fn start_scroll(&mut self, y: i32) -> bool {
        let visible = self.visible_rows();
        let max = self.limit();
        let Some(bar) = ScrollBar::new(visible, visible + max, self.scroll) else {
            return false;
        };
        if !(128..128 + bar.height).contains(&y) {
            return false;
        }
        if y < bar.top {
            self.scroll = self.scroll.saturating_sub(visible);
        } else if y >= bar.top + bar.size {
            self.scroll = (self.scroll + visible).min(max);
        } else {
            unsafe {
                let _ = SetCapture(self.hwnd);
            }
            self.drag_offset = Some(y - bar.top);
        }
        true
    }
    pub(super) fn drag_scroll(&mut self, y: i32, offset: i32) {
        let visible = self.visible_rows();
        let max = self.limit();
        if let Some(bar) = ScrollBar::new(visible, visible + max, self.scroll) {
            self.scroll = bar.position(y - offset, max);
        }
    }
    pub(super) fn stop_scroll(&mut self) {
        unsafe {
            if self.drag_offset.take().is_some() && GetCapture() == self.hwnd {
                let _ = ReleaseCapture();
            }
        }
    }
    pub fn click(&mut self, x: i32, y: i32, right: bool) {
        if (84..124).contains(&y) {
            if right {
                let id = menu(self.hwnd, &headers()[1..], self.list().columns >> 1, None);
                if id > 0 {
                    self.list_mut().columns ^= 1 << id;
                }
            } else if let Some((i, _, _)) = self
                .columns()
                .into_iter()
                .find(|(_, a, w)| x >= *a && x < a + w)
            {
                let l = self.list_mut();
                l.descending = if l.sort == COLUMNS[i] {
                    !l.descending
                } else {
                    matches!(i, 2 | 3)
                };
                l.sort = COLUMNS[i];
            }
            self.list_mut().rebuild();
            self.request();
        } else if let Some(row) = self.row_at(y) {
            // The sampler can reorder the list between the last paint and mouse input.
            let target = match self.painted.get(row - self.scroll) {
                Some(PaintedRow::Process(id)) => Some(*id),
                _ => None,
            };
            let list = self.list_mut();
            list.selected = target;
            if list.position().is_none() {
                list.selected = None;
                return;
            }
            if right {
                self.process_menu(None)
            }
        }
    }
    pub fn process_menu(&mut self, anchor: Option<POINT>) {
        let id = menu(
            self.hwnd,
            &[
                tr("Görevi sonlandır", "End task"),
                tr("Yeniden başlat", "Restart"),
                tr("Dosya konumunu aç", "Open file location"),
                tr("Özellikler", "Properties"),
            ],
            0,
            anchor,
        );
        self.action(id)
    }
    pub fn action(&mut self, n: usize) {
        let Some(id) = self.list().selected else {
            return;
        };
        let action = match n {
            1 => Action::End,
            2 => Action::Restart,
            3 => Action::Location,
            4 => Action::Properties,
            _ => return,
        };
        let name = self
            .list()
            .position()
            .and_then(|i| self.list().at(i))
            .map_or("", |r| &r.process.name);
        let label = match action {
            Action::Restart => tr("Yeniden başlatılsın mı?", "Restart task?"),
            _ => tr("Görev sonlandırılsın mı?", "End task?"),
        };
        let question = wide(&format!("{name}  (PID {})\n{label}", id.pid));
        if let Err(e) = act(id, action, || {
            !self.confirm
                || unsafe {
                    MessageBoxW(
                        Some(self.hwnd),
                        PCWSTR(question.as_ptr()),
                        TITLE,
                        MB_YESNO | MB_DEFBUTTON2 | MB_ICONWARNING,
                    ) == IDYES
                }
        }) {
            self.error = match e.kind() {
                io::ErrorKind::PermissionDenied => tr(
                    "Erişim reddedildi veya işlem korumalı.",
                    "Access denied or protected process.",
                )
                .into(),
                io::ErrorKind::NotFound => {
                    tr("İşlem artık çalışmıyor.", "Process no longer running.").into()
                }
                _ => e.to_string(),
            }
        }
    }
}
