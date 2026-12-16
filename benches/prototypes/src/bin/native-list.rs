use shanami_prototypes::*;
use windows::{
    Win32::{
        Foundation::*,
        Graphics::{
            Direct2D::{Common::*, *},
            DirectWrite::*,
            Gdi::*,
        },
        System::LibraryLoader::GetModuleHandleW,
        UI::{HiDpi::*, WindowsAndMessaging::*},
    },
    core::{Result, w},
};

struct View {
    data: Workload,
    target: ID2D1HwndRenderTarget,
    format: IDWriteTextFormat,
    ink: ID2D1SolidColorBrush,
    red: ID2D1SolidColorBrush,
}

impl View {
    unsafe fn new(hwnd: HWND, data: Workload) -> Result<Self> {
        unsafe {
            let factory: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let write: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let format = write.CreateTextFormat(
                w!("Consolas"),
                None,
                DWRITE_FONT_WEIGHT_NORMAL,
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                14.,
                w!("en-us"),
            )?;
            let dpi = GetDpiForWindow(hwnd) as f32;
            let mut client = RECT::default();
            GetClientRect(hwnd, &mut client)?;
            let target = factory.CreateHwndRenderTarget(
                &D2D1_RENDER_TARGET_PROPERTIES {
                    r#type: if std::env::var_os("SHANAMI_SOFTWARE").is_some() {
                        D2D1_RENDER_TARGET_TYPE_SOFTWARE
                    } else {
                        D2D1_RENDER_TARGET_TYPE_HARDWARE
                    },
                    dpiX: dpi,
                    dpiY: dpi,
                    ..Default::default()
                },
                &D2D1_HWND_RENDER_TARGET_PROPERTIES {
                    hwnd,
                    pixelSize: D2D_SIZE_U {
                        width: client.right as u32,
                        height: client.bottom as u32,
                    },
                    ..Default::default()
                },
            )?;
            let ink = target.CreateSolidColorBrush(
                &D2D1_COLOR_F {
                    a: 1.,
                    ..Default::default()
                },
                None,
            )?;
            let red = target.CreateSolidColorBrush(
                &D2D1_COLOR_F {
                    r: 192. / 255.,
                    g: 32. / 255.,
                    b: 48. / 255.,
                    a: 1.,
                },
                None,
            )?;
            Ok(Self {
                data,
                target,
                format,
                ink,
                red,
            })
        }
    }
    unsafe fn paint(&self) -> Result<()> {
        unsafe {
            let t = &self.target;
            t.BeginDraw();
            t.Clear(Some(&D2D1_COLOR_F {
                r: 1.,
                g: 1.,
                b: 1.,
                a: 1.,
            }));
            t.FillRectangle(
                &D2D_RECT_F {
                    left: 0.,
                    top: 0.,
                    right: 16.,
                    bottom: 16.,
                },
                if self.data.marker() {
                    &self.red
                } else {
                    &self.ink
                },
            );
            for (i, v) in self.data.graph.iter().enumerate() {
                let left = 24. + 13. * i as f32;
                t.FillRectangle(
                    &D2D_RECT_F {
                        left,
                        top: 92. - 88. * v,
                        right: left + 11.,
                        bottom: 92.,
                    },
                    &self.red,
                );
            }
            for (i, row) in self.data.view().iter().enumerate() {
                let top = 100. + 22. * i as f32;
                t.DrawText(
                    &row.encode_utf16().collect::<Vec<_>>(),
                    &self.format,
                    &D2D_RECT_F {
                        left: 24.,
                        top,
                        right: 836.,
                        bottom: top + 22.,
                    },
                    &self.ink,
                    D2D1_DRAW_TEXT_OPTIONS_CLIP,
                    DWRITE_MEASURING_MODE_NATURAL,
                );
            }
            t.EndDraw(None, None)
        }
    }
}

unsafe extern "system" fn handle(hwnd: HWND, msg: u32, key: WPARAM, param: LPARAM) -> LRESULT {
    unsafe {
        let view = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut View;
        match msg {
            WM_DESTROY => PostQuitMessage(0),
            WM_PAINT if !view.is_null() => {
                let mut ps = PAINTSTRUCT::default();
                let _ = BeginPaint(hwnd, &mut ps);
                let result = (*view).paint();
                let _ = EndPaint(hwnd, &ps);
                if result.is_err() {
                    PostQuitMessage(1);
                }
            }
            WM_KEYDOWN | WM_MOUSEWHEEL if !view.is_null() => {
                let delta = if msg == WM_MOUSEWHEEL {
                    -((key.0 >> 16) as i16).signum() as isize
                } else {
                    match key.0 {
                        40 => 1,
                        38 => -1,
                        _ => 0,
                    }
                };
                (*view).data.advance(delta);
                let _ = InvalidateRect(Some(hwnd), None, false);
            }
            _ => return DefWindowProcW(hwnd, msg, key, param),
        }
        LRESULT(0)
    }
}

fn main() -> Result<()> {
    let start = std::time::Instant::now();
    let data = Workload::load(std::env::args_os().nth(1).unwrap());
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let class = WNDCLASSW {
            lpfnWndProc: Some(handle),
            hInstance: GetModuleHandleW(None)?.into(),
            lpszClassName: w!("ShanamiPrototype"),
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            ..Default::default()
        };
        assert_ne!(RegisterClassW(&class), 0);
        let dpi = GetDpiForSystem();
        let mut rect = RECT {
            right: (WIDTH * dpi / 96) as i32,
            bottom: (HEIGHT * dpi / 96) as i32,
            ..Default::default()
        };
        let style = WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX;
        AdjustWindowRectExForDpi(&mut rect, style, false, WINDOW_EX_STYLE::default(), dpi)?;
        let hwnd = CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            class.lpszClassName,
            w!("Shanami — T04"),
            style,
            260,
            60,
            rect.right - rect.left,
            rect.bottom - rect.top,
            None,
            None,
            Some(class.hInstance),
            None,
        )?;
        let window_time = start.elapsed();
        let mut view = Box::new(View::new(hwnd, data)?);
        let target_time = start.elapsed();
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, (&raw mut *view) as isize);
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        let _ = InvalidateRect(Some(hwnd), None, false);
        let _ = UpdateWindow(hwnd);
        if std::env::var_os("SHANAMI_PROFILE").is_some() {
            eprintln!(
                "window={window_time:?} target={target_time:?} first_draw={:?}",
                start.elapsed()
            );
        }
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            DispatchMessageW(&msg);
        }
        assert_eq!(msg.wParam.0, 0);
    }
    Ok(())
}
