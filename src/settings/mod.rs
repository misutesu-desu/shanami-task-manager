use super::*;
use std::{fs, path::PathBuf};
fn file() -> io::Result<PathBuf> {
    let dir =
        PathBuf::from(std::env::var_os("APPDATA").ok_or(io::ErrorKind::NotFound)?).join("Shanami");
    fs::create_dir_all(&dir)?;
    Ok(dir.join("preferences.txt"))
}
pub struct Prefs {
    pub bounds: [i32; 4],
    pub page: usize,
    pub interval: u32,
    pub confirm: bool,
    pub top: bool,
    pub lists: [List; 2],
}
impl Prefs {
    pub fn restore_bounds(&self, hwnd: HWND) -> Result<()> {
        let [x, y, width, height] = self.bounds;
        if x == CW_USEDEFAULT {
            return Ok(());
        }
        // GetWindowPlacement and SetWindowPlacement share workspace coordinates.
        let placement = WINDOWPLACEMENT {
            length: size_of::<WINDOWPLACEMENT>() as u32,
            showCmd: SW_HIDE.0 as u32,
            rcNormalPosition: RECT {
                left: x,
                top: y,
                right: x.saturating_add(width),
                bottom: y.saturating_add(height),
            },
            ..Default::default()
        };
        unsafe { SetWindowPlacement(hwnd, &placement) }
    }
    pub fn load(dpi: i32) -> Self {
        let text = file().and_then(fs::read_to_string).unwrap_or_default();
        Self::parse(&text, dpi)
    }
    pub(super) fn parse(text: &str, dpi: i32) -> Self {
        let mut it = text.split_whitespace().map(|v| v.parse::<i32>().ok());
        let mut next = |default| it.next().flatten().unwrap_or(default);
        let mut bounds = [next(CW_USEDEFAULT), next(CW_USEDEFAULT), next(0), next(0)];
        let [x, y, w, h] = bounds;
        if !(500..=32768).contains(&w)
            || !(350..=32768).contains(&h)
            || unsafe {
                MonitorFromPoint(
                    POINT {
                        x: x.saturating_add(w / 2),
                        y: y.saturating_add(24),
                    },
                    MONITOR_DEFAULTTONULL,
                )
            }
            .is_invalid()
        {
            bounds = [
                CW_USEDEFAULT,
                CW_USEDEFAULT,
                (1080 * dpi / 96).min(unsafe { GetSystemMetrics(SM_CXSCREEN) }),
                (710 * dpi / 96).min(unsafe { GetSystemMetrics(SM_CYSCREEN) } - 50),
            ];
        }
        let page = next(0) as usize;
        let interval = next(1000).clamp(100, 1000) as u32;
        let confirm = next(1) != 0;
        let top = next(0) == 1;
        let mut lists = [List::new(true), List::new(false)];
        for l in &mut lists {
            l.columns = (next(l.columns as i32) as u8 & 63) | 1;
            l.sort = COLUMNS
                .get(next(0) as usize)
                .copied()
                .unwrap_or(Column::Name);
            l.descending = next(0) == 1;
        }
        Self {
            bounds,
            page: if page < 8 { page } else { 0 },
            interval,
            confirm,
            top,
            lists,
        }
    }
}
impl App {
    pub fn save(&self) -> io::Result<()> {
        let mut wp = WINDOWPLACEMENT {
            length: size_of::<WINDOWPLACEMENT>() as u32,
            ..Default::default()
        };
        unsafe {
            GetWindowPlacement(self.hwnd, &mut wp).map_err(io::Error::other)?;
        }
        let r = wp.rcNormalPosition;
        let mut text = format!(
            "{} {} {} {} {} {} {} {}",
            r.left,
            r.top,
            r.right - r.left,
            r.bottom - r.top,
            self.page,
            self.interval,
            self.confirm as u8,
            self.top as u8
        );
        for l in &self.lists {
            text.push_str(&format!(
                " {} {} {}",
                l.columns, l.sort as usize, l.descending as u8
            ));
        }
        fs::write(file()?, text)
    }
    pub fn set_top(&mut self, enabled: bool) {
        unsafe {
            if SetWindowPos(
                self.hwnd,
                Some(if enabled {
                    HWND_TOPMOST
                } else {
                    HWND_NOTOPMOST
                }),
                0,
                0,
                0,
                0,
                SWP_NOSIZE | SWP_NOMOVE | SWP_NOACTIVATE,
            )
            .is_ok()
            {
                self.top = enabled
            }
        }
    }
}
#[test]
fn restore_hidden_window_in_workspace() -> Result<()> {
    unsafe {
        let h = CreateWindowExW(
            Default::default(),
            w!("STATIC"),
            None,
            WS_OVERLAPPEDWINDOW,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            900,
            560,
            None,
            None,
            None,
            None,
        )?;
        let mut wp = WINDOWPLACEMENT {
            length: size_of::<WINDOWPLACEMENT>() as u32,
            ..Default::default()
        };
        GetWindowPlacement(h, &mut wp)?;
        let expected = wp.rcNormalPosition;
        let mut prefs = Prefs::parse("", 96);
        prefs.bounds = [
            expected.left,
            expected.top,
            expected.right - expected.left,
            expected.bottom - expected.top,
        ];
        SetWindowPos(h, None, 30, 40, 600, 420, SWP_NOACTIVATE | SWP_NOZORDER)?;
        prefs.restore_bounds(h)?;
        GetWindowPlacement(h, &mut wp)?;
        let visible = IsWindowVisible(h).as_bool();
        DestroyWindow(h)?;
        assert_eq!(wp.rcNormalPosition, expected);
        assert!(!visible);
    }
    Ok(())
}
#[test]
fn preferences() {
    let p = Prefs::parse("0 0 950 600 5 350 0 1 15 2 1 31 4 0", 96);
    assert_eq!(
        (p.page, p.interval, p.confirm, p.top),
        (5, 350, false, true)
    );
    assert_eq!(p.lists[1].sort, Column::Publisher);
    assert!(p.lists[0].descending);
    let p = Prefs::parse("0 0 0 0 -2 0 5 2 0 44", 96);
    assert_eq!((p.page, p.interval, p.lists[0].columns), (0, 100, 1));
    assert!(p.confirm && !p.top);
}
