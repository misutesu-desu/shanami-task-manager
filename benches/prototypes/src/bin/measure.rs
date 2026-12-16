use std::{
    os::windows::{io::AsRawHandle, process::CommandExt},
    process::{Child, Command},
    thread::sleep,
    time::{Duration, Instant},
};
use windows::{
    Win32::{
        Foundation::*,
        Graphics::{
            Direct3D::*,
            Direct3D11::*,
            Dxgi::{Common::*, *},
            Gdi::ClientToScreen,
        },
        System::{
            Performance::*, ProcessStatus::*, Threading::*,
            WindowsProgramming::QueryProcessCycleTime,
        },
        UI::{HiDpi::*, WindowsAndMessaging::*},
    },
    core::{Interface, Result},
};

struct Monitor {
    output: IDXGIOutputDuplication,
    context: ID3D11DeviceContext,
    texture: ID3D11Texture2D,
    bounds: RECT,
}

impl Monitor {
    unsafe fn new() -> Result<Self> {
        unsafe {
            let (mut dev, mut ctx) = (None, None);
            D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_HARDWARE,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut dev),
                None,
                Some(&mut ctx),
            )?;
            let dev = dev.unwrap();
            let screen: IDXGIOutput1 = dev
                .cast::<IDXGIDevice>()?
                .GetAdapter()?
                .EnumOutputs(0)?
                .cast()?;
            let bounds = screen.GetDesc()?.DesktopCoordinates;
            let output = screen.DuplicateOutput(&dev)?;
            let mut texture = None;
            dev.CreateTexture2D(
                &D3D11_TEXTURE2D_DESC {
                    Width: 384,
                    Height: 256,
                    MipLevels: 1,
                    ArraySize: 1,
                    Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    SampleDesc: DXGI_SAMPLE_DESC {
                        Count: 1,
                        Quality: 0,
                    },
                    Usage: D3D11_USAGE_STAGING,
                    CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
                    ..Default::default()
                },
                None,
                Some(&mut texture),
            )?;
            Ok(Self {
                output,
                context: ctx.unwrap(),
                texture: texture.unwrap(),
                bounds,
            })
        }
    }

    unsafe fn frame(&self, hwnd: HWND, red: bool) -> Result<Option<i64>> {
        unsafe {
            let mut origin = POINT::default();
            ClientToScreen(hwnd, &mut origin).ok()?;
            let left = (origin.x - self.bounds.left) as u32;
            let top = (origin.y - self.bounds.top) as u32;
            let dpi = GetDpiForWindow(hwnd);
            if left.saturating_add(384) > (self.bounds.right - self.bounds.left) as u32
                || top.saturating_add(256) > (self.bounds.bottom - self.bounds.top) as u32
                || !(96..=192).contains(&dpi)
            {
                return Ok(None);
            }
            let mut info = DXGI_OUTDUPL_FRAME_INFO::default();
            let mut resource = None;
            if let Err(e) = self.output.AcquireNextFrame(30, &mut info, &mut resource) {
                if e.code() == DXGI_ERROR_WAIT_TIMEOUT {
                    return Ok(None);
                }
                return Err(e);
            }
            let src: ID3D11Texture2D = resource.unwrap().cast()?;
            self.context.CopySubresourceRegion(
                &self.texture,
                0,
                0,
                0,
                0,
                &src,
                0,
                Some(&D3D11_BOX {
                    left,
                    top,
                    front: 0,
                    right: left + 384,
                    bottom: top + 256,
                    back: 1,
                }),
            );
            self.output.ReleaseFrame()?;
            let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
            self.context
                .Map(&self.texture, 0, D3D11_MAP_READ, 0, Some(&mut mapped))?;
            let pixel = |x: usize, y: usize| {
                *mapped
                    .pData
                    .cast::<u32>()
                    .add(y * (mapped.RowPitch as usize / 4) + x)
                    & 0xffffff
            };
            let color = pixel(8, 8);
            if std::env::var_os("SHANAMI_TRACE").is_some() {
                eprintln!(
                    "origin={left},{top} marker={color:x} field={:x} present={}",
                    pixel(42, 8),
                    info.LastPresentTime
                );
            }
            let marker = if red {
                color >> 16 > 140 && color & 255 < 100 && (color >> 8) & 255 < 100
            } else {
                color == 0
            };
            let y = (dpi as usize * 100) / 96;
            let drawn = marker
                && pixel(42, 8) > 0xeeeeee
                && (y..y + 48)
                    .flat_map(|j| (24..380).step_by(2).map(move |i| (i, j)))
                    .filter(|&(i, j)| pixel(i, j) < 0x909090)
                    .take(32)
                    .count()
                    == 32;
            self.context.Unmap(&self.texture, 0);
            Ok((drawn && info.LastPresentTime > 0).then_some(info.LastPresentTime))
        }
    }
}
fn ticks() -> i64 {
    let mut value = 0;
    unsafe {
        QueryPerformanceCounter(&mut value).unwrap();
    }
    value
}
fn resources(child: &Child) -> Result<(u64, usize, u64)> {
    let handle = HANDLE(child.as_raw_handle());
    let [mut create, mut end, mut kernel, mut user] = [FILETIME::default(); 4];
    let mut memory = PROCESS_MEMORY_COUNTERS_EX2::default();
    let mut cycles = 0;
    unsafe {
        QueryProcessCycleTime(handle, &mut cycles)?;
        GetProcessTimes(handle, &mut create, &mut end, &mut kernel, &mut user)?;
        K32GetProcessMemoryInfo(
            handle,
            (&raw mut memory).cast(),
            size_of_val(&memory) as u32,
        )
        .ok()?;
    }
    let time = |v: FILETIME| (u64::from(v.dwHighDateTime) << 32) | u64::from(v.dwLowDateTime);
    Ok((
        time(kernel) + time(user),
        memory.PrivateWorkingSetSize,
        cycles,
    ))
}
unsafe fn window(pid: u32) -> Option<HWND> {
    unsafe {
        let mut w = GetTopWindow(None).ok()?;
        loop {
            let mut owner = 0;
            GetWindowThreadProcessId(w, Some(&mut owner));
            if owner == pid && IsWindowVisible(w).as_bool() {
                let mut title = [0u16; 64];
                let n = GetWindowTextW(w, &mut title) as usize;
                if title[..n]
                    .iter()
                    .copied()
                    .eq(shanami_prototypes::TITLE.encode_utf16())
                {
                    return Some(w);
                }
            }
            w = GetWindow(w, GW_HWNDNEXT).ok()?;
        }
    }
}

fn main() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args().collect();
    let count: usize = args[3].parse()?;
    let steps: usize = args[4].parse()?;
    let idle: u64 = args[5].parse()?;
    let warm = args.get(6).is_some_and(|mode| mode == "warm");
    let mut freq = 0;
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        QueryPerformanceFrequency(&mut freq)?;
        use windows::Win32::System::Power::{
            ES_CONTINUOUS, ES_DISPLAY_REQUIRED, SetThreadExecutionState,
        };
        let _ = SetThreadExecutionState(ES_CONTINUOUS | ES_DISPLAY_REQUIRED);
    }
    let monitor = unsafe { Monitor::new()? };
    let ms = |n: i64| 1000. * n as f64 / freq as f64;
    println!("run,phase,index,elapsed_ms,latency_ms,cpu_100ns,private_ws,cycles");
    for i in 0..count {
        let start = ticks();
        let mut child = Command::new(&args[1])
            .arg(&args[2])
            .creation_flags(CREATE_NO_WINDOW.0)
            .spawn()?;
        let measured = (|| -> std::result::Result<(), Box<dyn std::error::Error>> {
            let hwnd = loop {
                if let Some(w) = unsafe { window(child.id()) } {
                    break w;
                }
                if let Some(status) = child.try_wait()? {
                    return Err(format!("process exited before window on run {i}: {status}").into());
                }
                if ms(ticks() - start) > 15000. {
                    return Err(format!("window timeout on run {i}").into());
                }
                sleep(Duration::from_millis(1));
            };
            unsafe {
                SetWindowPos(
                    hwnd,
                    Some(HWND_TOPMOST),
                    260,
                    60,
                    0,
                    0,
                    SWP_NOSIZE | SWP_NOACTIVATE,
                )?;
            }
            let mut last = start;
            for step in 0..=steps {
                if warm && step > 0 {
                    unsafe {
                        let _ = ShowWindow(hwnd, SW_HIDE);
                    }
                    sleep(Duration::from_millis(180));
                    if unsafe { IsWindowVisible(hwnd).as_bool() } {
                        return Err("window not hidden".into());
                    }
                }
                let sent = ticks();
                if warm && step > 0 {
                    unsafe {
                        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
                    }
                }
                if step > 0 {
                    let (key, scan) = if step % 2 == 1 {
                        (40, 0x01500001)
                    } else {
                        (38, 0x01480001)
                    };
                    unsafe {
                        PostMessageW(Some(hwnd), WM_KEYDOWN, WPARAM(key), LPARAM(scan))?;
                        PostMessageW(Some(hwnd), WM_KEYUP, WPARAM(key), LPARAM(scan | 0xc0000000))?;
                    }
                }
                let present = loop {
                    if let Some(p) = unsafe { monitor.frame(hwnd, step % 2 == 1)? }
                        && p > last
                        && (step == 0 || p >= sent)
                    {
                        break p;
                    }
                    if let Some(status) = child.try_wait()? {
                        return Err(
                            format!("process exited on run {i} step {step}: {status}").into()
                        );
                    }
                    if ms(ticks() - sent) > 15000. {
                        return Err(format!("frame timeout run {i} step {step}").into());
                    }
                };
                last = present;
                let (cpu, ram, cycles) = resources(&child)?;
                println!(
                    "{i},{},{step},{},{},{cpu},{ram},{cycles}",
                    if warm && step > 0 { "warm" } else { "frame" },
                    ms(present - start),
                    ms(present - sent)
                );
            }
            if i == 0 && idle > 0 {
                let begin = Instant::now();
                for j in 0..=idle {
                    sleep(Duration::from_secs(j).saturating_sub(begin.elapsed()));
                    let (cpu, ram, cycles) = resources(&child)?;
                    println!("{i},idle,{j},{},,{cpu},{ram},{cycles}", ms(ticks() - start));
                }
            }
            unsafe {
                PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0))?;
            }
            Ok(())
        })();
        if measured.is_err() {
            let _ = child.kill();
        }
        let status = child.wait()?;
        measured?;
        assert!(status.success());
        sleep(Duration::from_millis(150));
    }
    Ok(())
}
