use super::*;

#[derive(Default)]
pub(super) struct Clock {
    timer: Option<Owned<HANDLE>>,
    pub hz: u32,
}

fn next_tick(elapsed: u64, hz: u32) -> Option<i64> {
    const SECOND: u64 = 10_000_000;
    const END: u64 = 1_200_000;
    if elapsed >= END {
        return None;
    }
    let hz = u64::from(hz.clamp(1, 1000));
    let frame = elapsed * hz / SECOND + 1;
    let deadline = (frame * SECOND).div_ceil(hz).min(END);
    Some(-((deadline - elapsed) as i64))
}

impl Clock {
    pub fn start(&mut self, hwnd: HWND, start: Instant) -> bool {
        self.hz = refresh_hz(hwnd);
        if self.timer.is_none() {
            self.timer = unsafe {
                CreateWaitableTimerExW(
                    None,
                    None,
                    CREATE_WAITABLE_TIMER_HIGH_RESOLUTION,
                    TIMER_ALL_ACCESS.0,
                )
                .map(|t| Owned::new(t))
                .ok()
            };
        }
        self.arm(start)
    }
    fn arm(&self, start: Instant) -> bool {
        let Some(timer) = &self.timer else {
            return false;
        };
        let Some(due) = next_tick((start.elapsed().as_nanos() / 100) as u64, self.hz) else {
            return false;
        };
        unsafe { SetWaitableTimer(**timer, &due, 0, None, None, false).is_ok() }
    }
    pub fn cancel(&self) {
        if let Some(timer) = &self.timer {
            unsafe {
                let _ = CancelWaitableTimer(**timer);
            }
        }
    }
}

// Wait on the message queue and the next frame together, without holding the window state.
pub(super) fn next_message(msg: &mut MSG) -> Result<bool> {
    unsafe {
        loop {
            if PeekMessageW(msg, None, 0, 0, PM_REMOVE).as_bool() {
                return Ok(msg.message != WM_QUIT);
            }
            let timer = APP.with(|cell| {
                let state = cell.borrow();
                let app = state.as_ref()?;
                app.animation?;
                Some(**app.clock.timer.as_ref()?)
            });
            let event = MsgWaitForMultipleObjectsEx(
                timer.as_slice().into(),
                INFINITE,
                QS_ALLINPUT,
                MWMO_INPUTAVAILABLE,
            );
            if event == WAIT_FAILED {
                return Err(windows::core::Error::from_thread());
            }
            if timer.is_some() && event == WAIT_OBJECT_0 {
                APP.with(|cell| {
                    if let Some(app) = cell.borrow_mut().as_mut()
                        && let Some((start, _)) = app.animation
                    {
                        if !app.clock.arm(start) {
                            app.animation = None;
                        }
                        redraw(app.hwnd);
                    }
                });
            }
        }
    }
}

#[test]
fn frame_deadlines_follow_monitor_and_skip_missed_frames() {
    assert_eq!(next_tick(0, 60), Some(-166667));
    assert_eq!(next_tick(0, 144), Some(-69445));
    assert_eq!(next_tick(0, 240), Some(-41667));
    assert_eq!(next_tick(500001, 60), Some(-166666));
    assert_eq!(next_tick(1199999, 144), Some(-1));
    assert_eq!(next_tick(1200000, 144), None);
}
