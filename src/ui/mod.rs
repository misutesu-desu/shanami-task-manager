use shanami_task_manager::{
    processes::*,
    sampling::*,
    windows::{ProcessSource, actions::*, performance::*, wide},
};
use std::{cell::RefCell, collections::VecDeque, io, time::Instant};
use windows::{
    Win32::{
        Foundation::*,
        Globalization::*,
        Graphics::{Dwm::*, Gdi::*},
        System::{LibraryLoader::*, Registry::*, Threading::*},
        UI::{HiDpi::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
    core::{Owned, PCWSTR, Result, w},
};
mod animation;
mod canvas;
mod graphs;
mod instance;
mod keyboard;
mod pages;
#[path = "../settings/mod.rs"]
mod settings;
mod table;
#[path = "../updates/mod.rs"]
mod updates;
use canvas::*;
const CLASS: PCWSTR = w!("Shanami.TaskManager.Main");
const TITLE: PCWSTR = w!("Shanami Task Manager");
const READY: u32 = WM_APP + 1;
const SHOW: u32 = WM_APP + 2;
const PAGES: [Page; 8] = [
    Page::Processes,
    Page::Performance,
    Page::History,
    Page::Startup,
    Page::Users,
    Page::Details,
    Page::Services,
    Page::Settings,
];
#[cfg(test)]
mod tests;
#[cfg(test)]
thread_local! {static TEST_LANG:std::cell::Cell<Option<bool>>=const{std::cell::Cell::new(None)};}
fn tr<'a>(turkish: &'a str, english: &'a str) -> &'a str {
    #[cfg(test)]
    if let Some(t) = TEST_LANG.get() {
        return if t { turkish } else { english };
    }
    if unsafe { GetUserDefaultUILanguage() } & 1023 == 31 {
        turkish
    } else {
        english
    }
}
fn names() -> [&'static str; 8] {
    [
        tr("İşlemler", "Processes"),
        tr("Performans", "Performance"),
        tr("Uygulama geçmişi", "App history"),
        tr("Başlangıç", "Startup apps"),
        tr("Kullanıcılar", "Users"),
        tr("Ayrıntılar", "Details"),
        tr("Hizmetler", "Services"),
        tr("Ayarlar", "Settings"),
    ]
}
thread_local! {static EDIT_DARK:std::cell::Cell<bool>=const{std::cell::Cell::new(false)};}
fn dark_mode(hwnd: HWND) -> bool {
    unsafe {
        let mut light = 1u32;
        let _ = RegGetValueW(
            HKEY_CURRENT_USER,
            w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"),
            w!("AppsUseLightTheme"),
            RRF_RT_REG_DWORD,
            None,
            Some((&raw mut light).cast()),
            Some(&mut 4),
        );
        let dark = i32::from(light == 0);
        EDIT_DARK.set(dark != 0);
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            (&raw const dark).cast(),
            4,
        );
        dark != 0
    }
}
enum Frame {
    Rows(Vec<Row>),
    Graph(Sample),
    Grid(pages::Grid),
}
enum PaintedRow {
    Group,
    Process(shanami_task_manager::model::Identity),
    Service(String),
    Startup(shanami_task_manager::windows::startup::Entry),
}
struct App {
    font: HFONT,
    hwnd: HWND,
    edit: HWND,
    canvas: Option<Canvas>,
    dark: bool,
    width: i32,
    height: i32,
    scale: f32,
    page: usize,
    lists: [List; 2],
    scroll: usize,
    drag_offset: Option<i32>,
    wheel: i32,
    graph: VecDeque<Sample>,
    grid: pages::Grid,
    focus_row: Option<usize>,
    painted: Vec<PaintedRow>,
    pending: Option<pages::Pending>,
    worker: Sampler<io::Result<Frame>>,
    error: String,
    filter_error: Option<String>,
    interval: u32,
    confirm: bool,
    top: bool,
    login: Option<bool>,
    animation: Option<(Instant, i32)>,
    clock: animation::Clock,
    paused: bool,
}
thread_local! {static APP:RefCell<Option<App>>=const{RefCell::new(None)};}
fn redraw(hwnd: HWND) {
    unsafe {
        let _ = InvalidateRect(Some(hwnd), None, false);
    }
}
impl App {
    fn list(&self) -> &List {
        &self.lists[usize::from(self.page == 5)]
    }
    fn list_mut(&mut self) -> &mut List {
        &mut self.lists[usize::from(self.page == 5)]
    }
    fn processes(&self) -> bool {
        matches!(self.page, 0 | 5)
    }
    fn request(&self) {
        let l = self.list();
        let d = if self.paused || self.filter_error.is_some() {
            None
        } else {
            Demand::for_page(
                PAGES[self.page],
                l.fields(),
                l.query.required(l.sort),
                vec![],
            )
        };
        let _ = self.worker.configure(d, self.interval);
    }
    fn resize_search_font(&mut self, dpi: i32) {
        unsafe {
            let font = CreateFontW(
                -14 * dpi / 96,
                0,
                0,
                0,
                400,
                0,
                0,
                0,
                DEFAULT_CHARSET,
                OUT_DEFAULT_PRECIS,
                CLIP_DEFAULT_PRECIS,
                CLEARTYPE_QUALITY,
                0,
                w!("Segoe UI"),
            );
            if font.is_invalid() {
                return;
            }
            SendMessageW(
                self.edit,
                WM_SETFONT,
                Some(WPARAM(font.0 as usize)),
                Some(LPARAM(1)),
            );
            let previous = std::mem::replace(&mut self.font, font);
            if !previous.is_invalid() {
                let _ = DeleteObject(previous.into());
            }
        }
    }
    fn layout(&mut self) {
        self.painted.clear();
        unsafe {
            let mut r = RECT::default();
            let _ = GetClientRect(self.hwnd, &mut r);
            let dpi = GetDpiForWindow(self.hwnd) as i32;
            let scale = dpi as f32 / 96.;
            if self.font.is_invalid() || self.scale != scale {
                self.resize_search_font(dpi);
            }
            self.scale = scale;
            let px = |v: i32| (v as f32 * self.scale) as i32;
            self.width = (r.right as f32 / self.scale) as i32;
            self.height = (r.bottom as f32 / self.scale) as i32;
            self.canvas = None;
            let _ = MoveWindow(
                self.edit,
                px(self.width - 330),
                px(29),
                px(298),
                px(21),
                true,
            );
            let _ = ShowWindow(
                self.edit,
                if self.processes() { SW_SHOWNA } else { SW_HIDE },
            );
        }
    }
    fn navigate(&mut self, p: usize) {
        if p == 7 {
            self.login = shanami_task_manager::windows::startup::at_login().ok();
        }
        let start = Instant::now();
        self.animation = self
            .clock
            .start(self.hwnd, start)
            .then(|| (start, self.nav_y(self.page)));
        self.page = p;
        self.stop_scroll();
        self.wheel = 0;
        self.scroll = 0;
        self.error.clear();
        self.filter_error = None;
        self.graph.clear();
        self.grid = pages::Grid::default();
        self.focus_row = None;
        self.layout();
        if self.processes() {
            self.search()
        } else {
            self.request()
        }
        unsafe {
            let _ = SetFocus(Some(self.hwnd));
        }
    }
    fn nav_y(&self, p: usize) -> i32 {
        if p == 7 {
            self.height - 58
        } else {
            84 + p as i32 * 44
        }
    }
    fn search(&mut self) {
        let mut buf = [0u16; 32768];
        let n = unsafe { GetWindowTextW(self.edit, &mut buf) };
        self.apply_filter(&String::from_utf16_lossy(&buf[..n as usize]));
    }
    fn apply_filter(&mut self, input: &str) {
        self.filter_error = None;
        self.stop_scroll();
        self.wheel = 0;
        self.scroll = 0;
        self.painted.clear();
        match Query::parse(input) {
            Ok(q) => {
                self.error.clear();
                self.list_mut().query = q;
                self.list_mut().rebuild();
            }
            Err(v) => {
                self.filter_error =
                    Some(format!("{} {v}", tr("Geçersiz filtre", "Invalid filter")));
                self.list_mut().refresh(Vec::new());
            }
        }
        self.request();
    }
    fn receive(&mut self) {
        match self.worker.take() {
            Some(Ok(Frame::Grid(g))) => {
                self.focus_row = self.grid.reselect(&g, self.page, self.focus_row);
                self.grid = g;
            }
            Some(Ok(Frame::Rows(r))) => self.list_mut().refresh(r),
            Some(Ok(Frame::Graph(s))) => {
                while self
                    .graph
                    .front()
                    .is_some_and(|a| s.at.duration_since(a.at).as_secs() > 60)
                {
                    self.graph.pop_front();
                }
                self.graph.push_back(s);
            }
            Some(Err(e)) => self.error = e.to_string(),
            None => (),
        }
        self.scroll = self.scroll.min(self.limit());
    }
    fn paint(&mut self) -> Result<()> {
        if self.paused {
            return Ok(());
        }
        if self
            .canvas
            .as_ref()
            .is_none_or(|c| c.gpu != (self.page == 1) || c.dark != self.dark)
        {
            self.canvas = Some(Canvas::new(self.hwnd, self.dark, self.page == 1)?);
        }
        let mut painted = std::mem::take(&mut self.painted);
        painted.clear();
        let c = self.canvas.as_ref().unwrap();
        c.begin();
        c.fill([0, 0, 201, self.height], c.card, 0.);
        c.fill([19, 22, 34, 34], 0xc92142, 9.);
        for (x, y, u, v) in [
            (24., 40., 29., 40.),
            (29., 40., 33., 31.),
            (33., 31., 38., 47.),
            (38., 47., 42., 36.),
            (42., 36., 48., 36.),
        ] {
            c.segment((x, y), (u, v), 0xffffff)
        }
        c.label([64, 16, 132, 44], "Shanami", 5, c.ink);
        let pos = self.nav_y(self.page);
        let offset = self.animation.map_or(0, |(start, y)| {
            ((y - pos) as f32 * (1. - start.elapsed().as_secs_f32() / 0.12).max(0.).powi(3)) as i32
        });
        c.fill([10, pos + offset, 181, 39], c.active, 7.);
        c.fill([10, pos + offset + 9, 4, 21], c.accent, 2.);
        for i in 0..8 {
            let y = self.nav_y(i);
            let color = if self.page == i { c.accent } else { c.ink };
            c.label(
                [24, y, 24, 39],
                [
                    "\u{e9d9}", "\u{e9d2}", "\u{e81c}", "\u{e7e8}", "\u{e716}", "\u{e8fd}",
                    "\u{e90f}", "\u{e713}",
                ][i],
                4,
                color,
            );
            c.label(
                [55, y, 133, 39],
                names()[i],
                if i == self.page { 2 } else { 0 },
                color,
            );
        }
        c.label([224, 13, 290, 50], names()[self.page], 3, c.ink);
        if self.processes() {
            c.fill([self.width - 369, 20, 349, 38], c.card, 7.);
            c.label([self.width - 358, 20, 25, 38], "\u{e721}", 4, c.sub);
            c.fill(
                [self.width - 365, 57, 340, 1],
                if unsafe { GetFocus() } == self.edit {
                    c.accent
                } else {
                    c.line
                },
                0.,
            );
            self.paint_list(c, &mut painted)
        } else if self.page == 1 {
            c.label(
                [self.width - 170, 18, 150, 40],
                tr("Son 60 saniye", "Last 60 seconds"),
                0,
                c.sub,
            );
            graphs::draw(c, self)
        } else if self.page != 7 {
            self.paint_grid(c, &mut painted)
        } else if self.page == 7 {
            for (i, s) in [
                format!(
                    "{}     {} ms",
                    tr("Yenileme aralığı", "Refresh interval"),
                    self.interval
                ),
                format!(
                    "{}     {}",
                    tr("Sonlandırma onayı", "Confirm termination"),
                    if self.confirm {
                        tr("Açık", "On")
                    } else {
                        tr("Kapalı", "Off")
                    }
                ),
                format!(
                    "{}     {}",
                    tr("Her zaman üstte", "Always on top"),
                    if self.top {
                        tr("Açık", "On")
                    } else {
                        tr("Kapalı", "Off")
                    }
                ),
                format!(
                    "{}     {}",
                    tr("Oturum açıldığında çalıştır", "Start at sign-in"),
                    match self.login {
                        Some(true) => tr("Açık", "On"),
                        Some(false) => tr("Kapalı", "Off"),
                        None => tr("Kayıt doğrulanamadı", "Entry could not be verified"),
                    }
                ),
                format!(
                    "{}     v{}",
                    tr("Güncellemeleri denetle", "Check for updates"),
                    env!("CARGO_PKG_VERSION")
                ),
                tr("Tamamen çık", "Exit Shanami").into(),
            ]
            .iter()
            .enumerate()
            {
                let y = 86 + i as i32 * 60;
                c.fill(
                    [222, y, self.width - 244, 54],
                    if self.focus_row == Some(i) {
                        c.active
                    } else {
                        c.card
                    },
                    8.,
                );
                c.label([241, y, self.width - 300, 54], s, 2, c.ink);
            }
        }
        let message = self.filter_error.as_deref().unwrap_or(&self.error);
        if !message.is_empty() {
            c.fill([220, self.height - 40, self.width - 240, 36], c.active, 6.);
            c.label(
                [230, self.height - 40, self.width - 260, 36],
                message,
                2,
                c.accent,
            );
        }
        c.end()?;
        self.painted = painted;
        Ok(())
    }
}
fn refresh_hz(hwnd: HWND) -> u32 {
    unsafe {
        let mut info = MONITORINFOEXW::default();
        info.monitorInfo.cbSize = size_of_val(&info) as u32;
        let mut mode = DEVMODEW {
            dmSize: size_of::<DEVMODEW>() as u16,
            ..Default::default()
        };
        if GetMonitorInfoW(
            MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST),
            &mut info.monitorInfo,
        )
        .as_bool()
            && EnumDisplaySettingsW(
                PCWSTR(info.szDevice.as_ptr()),
                ENUM_CURRENT_SETTINGS,
                &mut mode,
            )
            .as_bool()
            && mode.dmDisplayFrequency > 1
        {
            mode.dmDisplayFrequency
        } else {
            60
        }
    }
}

unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        if m == WM_CTLCOLOREDIT {
            let dc = HDC(w.0 as *mut _);
            let dark = EDIT_DARK.get();
            let bg = COLORREF(if dark { 0x292424 } else { 0xffffff });
            SetBkColor(dc, bg);
            SetDCBrushColor(dc, bg);
            SetTextColor(dc, COLORREF(if dark { 0xfaf7f7 } else { 0x272120 }));
            return LRESULT(GetStockObject(DC_BRUSH).0 as isize);
        }
        if m == WM_DESTROY {
            PostQuitMessage(0);
            return LRESULT(0);
        }
        if m == WM_GETMINMAXINFO {
            let scale = GetDpiForWindow(h) as f32 / 96.;
            (*(l.0 as *mut MINMAXINFO)).ptMinTrackSize = POINT {
                x: (850. * scale) as i32,
                y: (550. * scale) as i32,
            };
            return LRESULT(0);
        }
        if m == WM_DPICHANGED {
            let r = *(l.0 as *const RECT);
            let _ = SetWindowPos(
                h,
                None,
                r.left,
                r.top,
                r.right - r.left,
                r.bottom - r.top,
                SWP_NOZORDER,
            );
            return LRESULT(0);
        }
        if m == WM_ENDSESSION && w.0 != 0 {
            APP.with(|cell| {
                if let Ok(state) = cell.try_borrow()
                    && let Some(a) = state.as_ref()
                {
                    let _ = a.save();
                }
            });
        }
        if m == SHOW {
            if IsIconic(h).as_bool() {
                let _ = ShowWindow(h, SW_RESTORE);
            } else if !IsWindowVisible(h).as_bool() {
                let _ = ShowWindow(h, SW_SHOW);
            }
            let popup = GetLastActivePopup(h);
            let target = if IsWindowVisible(popup).as_bool() {
                popup
            } else {
                h
            };
            if !SetForegroundWindow(target).as_bool() && GetForegroundWindow() != target {
                let _ = FlashWindowEx(&FLASHWINFO {
                    cbSize: size_of::<FLASHWINFO>() as u32,
                    hwnd: h,
                    dwFlags: FLASHW_TRAY,
                    uCount: 3,
                    dwTimeout: 0,
                });
            }
        }
        let handled = APP.with(|cell| {
            let Ok(mut state) = cell.try_borrow_mut() else {
                return false;
            };
            let Some(a) = state.as_mut() else {
                return false;
            };
            match m {
                WM_ERASEBKGND => return true,
                WM_PAINT => {
                    let mut ps = PAINTSTRUCT::default();
                    let _ = BeginPaint(h, &mut ps);
                    if a.paint().is_err() {
                        a.canvas = None;
                        redraw(h)
                    }
                    let _ = EndPaint(h, &ps);
                    return true;
                }
                WM_SETTINGCHANGE | WM_THEMECHANGED => {
                    a.dark = dark_mode(h);
                    redraw(a.edit);
                }
                WM_CLOSE => {
                    a.stop_scroll();
                    if let Err(e) = a.save() {
                        a.error = e.to_string()
                    }
                    a.paused = true;
                    a.animation = None;
                    a.clock.cancel();
                    a.request();
                    a.canvas = None;
                    a.graph.clear();
                    let _ = ShowWindow(h, SW_HIDE);
                    return true;
                }
                WM_DISPLAYCHANGE | WM_MOVE if a.animation.is_some() => {
                    a.clock.hz = refresh_hz(h);
                }
                WM_SIZE | SHOW => {
                    let paused = IsIconic(h).as_bool() || !IsWindowVisible(h).as_bool();
                    if m == SHOW && a.paused == paused {
                        return true;
                    }
                    if a.paused != paused {
                        a.paused = paused;
                        a.request()
                    }
                    if paused {
                        a.stop_scroll();
                        a.animation = None;
                        a.clock.cancel();
                        a.canvas = None;
                        a.graph.clear();
                    } else {
                        a.layout();
                        a.scroll = a.scroll.min(a.limit());
                    }
                }
                READY => a.receive(),
                n if n == WM_APP + 3 => a.complete(),
                WM_COMMAND if l.0 == a.edit.0 as isize && w.0 >> 16 == EN_CHANGE as usize => {
                    a.search()
                }
                WM_MOUSEWHEEL => {
                    a.wheel -= (w.0 >> 16) as i16 as i32;
                    let delta = (a.wheel / 40) as isize;
                    a.wheel %= 40;
                    if delta == 0 {
                        return true;
                    }
                    a.scroll = a.scroll.saturating_add_signed(delta).min(a.limit())
                }
                WM_MOUSEMOVE => {
                    let Some(offset) = a.drag_offset else {
                        return false;
                    };
                    let y = ((l.0 >> 16) as i16 as f32 / a.scale) as i32;
                    a.drag_scroll(y, offset);
                }
                WM_CAPTURECHANGED => {
                    a.drag_offset = None;
                    return false;
                }
                WM_LBUTTONUP | WM_CANCELMODE if a.drag_offset.is_some() => {
                    a.stop_scroll();
                    return false;
                }
                WM_LBUTTONDOWN | WM_RBUTTONDOWN => {
                    let _ = SetFocus(Some(h));
                    let x = (l.0 as i16 as f32 / a.scale) as i32;
                    let y = ((l.0 >> 16) as i16 as f32 / a.scale) as i32;
                    if m == WM_LBUTTONDOWN
                        && (a.width - 32..a.width - 16).contains(&x)
                        && a.start_scroll(y)
                    {
                        redraw(h);
                        return true;
                    }
                    if x < 201 {
                        if let Some(i) =
                            (0..8).find(|i| (a.nav_y(*i)..a.nav_y(*i) + 39).contains(&y))
                        {
                            a.navigate(i)
                        }
                    } else if !(220..a.width - 20).contains(&x) {
                        return true;
                    } else if a.processes() {
                        a.click(x, y, m == WM_RBUTTONDOWN)
                    } else if a.page == 7 {
                        if m == WM_LBUTTONDOWN
                            && (222..a.width - 22).contains(&x)
                            && (86..440).contains(&y)
                            && (y - 86) % 60 < 54
                        {
                            a.setting(((y - 86) / 60) as usize)
                        }
                    } else {
                        a.grid_click(y, m == WM_RBUTTONDOWN)
                    }
                }
                WM_KEYDOWN | WM_SYSKEYDOWN => match w.0 {
                    0x0d | 0x20 | 0x2e | 0x45 | 0x52 | 0x4f | 0x79 | 0x5d
                        if l.0 & (1 << 30) != 0 =>
                    {
                        return true;
                    }
                    0x09 if GetKeyState(0x11) < 0 => {
                        a.navigate((a.page + if GetKeyState(0x10) < 0 { 7 } else { 1 }) % 8)
                    }
                    0x09 if a.processes() => {
                        let _ = SetFocus(Some(a.edit));
                    }
                    0x45 if GetKeyState(0x12) < 0 && a.processes() => a.action(1),
                    0x52 if GetKeyState(0x12) < 0 && a.processes() => a.action(2),
                    0x0d if GetKeyState(0x12) < 0 && a.processes() => a.action(4),
                    0x4f if GetKeyState(0x12) < 0 && a.processes() => a.action(3),
                    0xbc if GetKeyState(0x11) < 0 => a.navigate(7),
                    0x21..=0x24 | 0x26 | 0x28 => a.move_selection(w.0),
                    0x79 if GetKeyState(0x10) < 0 => a.context_menu(),
                    0x5d => a.context_menu(),
                    0x20 | 0x0d if a.page == 7 => {
                        if let Some(i) = a.focus_row {
                            a.setting(i)
                        }
                    }
                    0x0d if matches!(a.page, 3 | 6) => a.context_menu(),
                    0x31..=0x38 if GetKeyState(0x12) < 0 => a.navigate(w.0 - 0x31),
                    0x46 if (GetKeyState(0x11) < 0 || GetKeyState(0x12) < 0) && a.processes() => {
                        let _ = SetFocus(Some(a.edit));
                        SendMessageW(a.edit, 0xb1, Some(WPARAM(0)), Some(LPARAM(-1)));
                    }
                    0x74 => a.request(),
                    0x2e if a.processes() => a.action(1),

                    0x1b => {
                        let _ = PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0));
                    }
                    _ => return false,
                },
                _ => return false,
            }
            redraw(h);
            true
        });
        if m == SHOW {
            LRESULT(isize::from(
                IsWindowVisible(h).as_bool() && !IsIconic(h).as_bool(),
            ))
        } else if handled {
            LRESULT(0)
        } else {
            DefWindowProcW(h, m, w, l)
        }
    }
}
pub fn run() -> Result<()> {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let Some(_lock) = instance::acquire(
            w!(r"Local\Shanami.TaskManager.Instance"),
            instance::activate,
        )?
        else {
            return Ok(());
        };
        let instance = HINSTANCE(GetModuleHandleW(None)?.0);
        let wc = WNDCLASSW {
            hInstance: instance,
            lpfnWndProc: Some(proc),
            lpszClassName: CLASS,
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            hIcon: LoadIconW(Some(instance), PCWSTR(std::ptr::without_provenance(1)))?,
            ..Default::default()
        };
        RegisterClassW(&wc);
        let dpi = GetDpiForSystem() as i32;
        let prefs = settings::Prefs::load(dpi);
        let [_, _, width, height] = prefs.bounds;
        let h = CreateWindowExW(
            Default::default(),
            CLASS,
            TITLE,
            WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            width,
            height,
            None,
            None,
            Some(instance),
            None,
        )?;
        prefs.restore_bounds(h)?;
        let edit = CreateWindowExW(
            Default::default(),
            w!("EDIT"),
            None,
            WS_CHILD | WS_TABSTOP | WINDOW_STYLE(ES_AUTOHSCROLL as u32),
            0,
            0,
            1,
            1,
            Some(h),
            None,
            Some(instance),
            None,
        )?;
        let hint = wide(tr(
            "Ad, PID, yayıncı veya yol ara",
            "Search name, PID, publisher or path",
        ));
        SendMessageW(
            edit,
            0x1501,
            Some(WPARAM(1)),
            Some(LPARAM(hint.as_ptr() as isize)),
        );
        let mut app = App::create(h, edit, prefs)?;
        app.set_top(app.top);
        app.layout();
        app.paused = true;
        APP.with(|cell| cell.replace(Some(app)));
        let _ = ShowWindow(h, SW_SHOW);
        if !IsWindowVisible(h).as_bool() {
            let _ = ShowWindow(h, SW_SHOW);
        }
        APP.with(|cell| {
            if let Some(app) = cell.borrow_mut().as_mut() {
                app.paused = IsIconic(h).as_bool() || !IsWindowVisible(h).as_bool();
                app.request();
            }
        });
        let mut msg = MSG::default();
        while animation::next_message(&mut msg)? {
            if msg.hwnd == edit
                && ((msg.message == WM_KEYDOWN
                    && GetKeyState(0x11) < 0
                    && matches!(msg.wParam.0, 9 | 0xbc | 0x46))
                    || msg.message == WM_SYSKEYDOWN
                    || msg.message == WM_KEYDOWN && msg.wParam.0 == 0x74)
            {
                SendMessageW(h, msg.message, Some(msg.wParam), Some(msg.lParam));
                continue;
            }
            if msg.hwnd == edit && msg.message == WM_KEYDOWN && matches!(msg.wParam.0, 9 | 13 | 27)
            {
                if msg.wParam.0 == 27 {
                    SetWindowTextW(edit, w!(""))?;
                }
                let _ = SetFocus(Some(h));
                continue;
            }
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
            // Nested menu loops can dispatch the completion message while App is borrowed.
            APP.with(|cell| {
                if let Some(app) = cell.borrow_mut().as_mut()
                    && app.pending.is_some()
                {
                    app.complete();
                }
            });
        }
        if let Some(a) = APP.with(|cell| cell.take()) {
            a.save().map_err(windows::core::Error::from)?;
        }
        let _ = DestroyWindow(h);

        Ok(())
    }
}
impl App {
    fn create(h: HWND, edit: HWND, prefs: settings::Prefs) -> Result<Self> {
        unsafe {
            let raw = h.0 as usize;
            let worker = Sampler::new(
                || {
                    let mut source = ProcessSource::default();
                    let mut counters = None;
                    move |d, cancel| {
                        if matches!(d, Demand::Performance) {
                            return Ok(Frame::Graph(
                                counters.get_or_insert_with(Counters::start).read(),
                            ));
                        }
                        counters = None;
                        match d {
                            Demand::Startup => pages::startup_grid().map(Frame::Grid),
                            Demand::History => pages::history(cancel).map(Frame::Grid),
                            Demand::Users => {
                                pages::users(&source.read(d, cancel)?).map(Frame::Grid)
                            }
                            Demand::Services => pages::service_grid().map(Frame::Grid),
                            _ => source.read(d, cancel).map(Frame::Rows),
                        }
                    }
                },
                move || {
                    let _ = PostMessageW(Some(HWND(raw as *mut _)), READY, WPARAM(0), LPARAM(0));
                },
            )
            .map_err(windows::core::Error::from)?;
            let app = App {
                font: HFONT::default(),
                hwnd: h,
                edit,
                canvas: None,
                dark: dark_mode(h),
                width: 0,
                height: 0,
                scale: 1.,
                page: prefs.page,
                lists: prefs.lists,
                scroll: 0,
                drag_offset: None,
                wheel: 0,
                graph: VecDeque::new(),
                grid: pages::Grid::default(),
                focus_row: None,
                painted: Vec::new(),
                pending: None,
                worker,
                error: String::new(),
                filter_error: None,
                interval: prefs.interval,
                confirm: prefs.confirm,
                top: prefs.top,
                login: if prefs.page == 7 {
                    shanami_task_manager::windows::startup::at_login().ok()
                } else {
                    None
                },
                animation: None,
                clock: animation::Clock::default(),
                paused: false,
            };
            Ok(app)
        }
    }
}
impl Drop for App {
    fn drop(&mut self) {
        unsafe {
            if !self.font.is_invalid() {
                let _ = DeleteObject(self.font.into());
            }
        }
    }
}
