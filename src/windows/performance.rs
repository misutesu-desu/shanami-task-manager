use super::*;
use windows::Win32::System::{Performance::*, SystemInformation::*};

#[derive(Clone, Debug)]
pub struct Sample {
    pub at: Instant,
    pub values: [Option<f64>; 5],
}

#[derive(Default)]
pub struct Counters {
    query: PDH_HQUERY,
    handles: [PDH_HCOUNTER; 4],
}
impl Drop for Counters {
    fn drop(&mut self) {
        unsafe {
            if !self.query.is_invalid() {
                PdhCloseQuery(self.query);
            }
        }
    }
}
fn valid(v: PDH_FMT_COUNTERVALUE) -> Option<f64> {
    let n = unsafe { v.Anonymous.doubleValue };
    (v.CStatus <= 1 && n.is_finite() && n >= 0.).then_some(n)
}
fn single(h: PDH_HCOUNTER) -> Option<f64> {
    let mut value = PDH_FMT_COUNTERVALUE::default();
    if h.is_invalid()
        || unsafe { PdhGetFormattedCounterValue(h, PDH_FMT_DOUBLE, None, &mut value) } != 0
    {
        return None;
    }
    valid(value)
}
fn array(h: PDH_HCOUNTER, gpu: bool) -> Option<f64> {
    if h.is_invalid() {
        return None;
    }
    let (mut size, mut n) = (0, 0);
    unsafe {
        PdhGetFormattedCounterArrayW(h, PDH_FMT_DOUBLE, &mut size, &mut n, None);
        if size == 0 || size > 64 * 1024 * 1024 {
            return None;
        }
        let mut data = vec![0u64; (size as usize).div_ceil(8)];
        let p = data.as_mut_ptr().cast::<PDH_FMT_COUNTERVALUE_ITEM_W>();
        if PdhGetFormattedCounterArrayW(h, PDH_FMT_DOUBLE, &mut size, &mut n, Some(p)) != 0 {
            return None;
        }
        let mut totals = HashMap::<String, f64>::new();
        for item in std::slice::from_raw_parts(p, n as usize) {
            if let Some(v) = valid(item.FmtValue) {
                let key = if gpu {
                    let name = item.szName.to_string().ok()?;
                    name.split_once("_luid_")?.1.to_owned()
                } else {
                    String::new()
                };
                *totals.entry(key).or_default() += v;
            }
        }
        totals
            .into_values()
            .reduce(f64::max)
            .map(|n| if gpu { n.min(100.) } else { n })
    }
}
impl Counters {
    pub fn start() -> Self {
        let mut c = Self::default();
        unsafe {
            if PdhOpenQueryW(None, 0, &mut c.query) == 0 {
                for (handle, name) in c.handles.iter_mut().zip([
                    r"\Processor(_Total)\% Processor Time",
                    r"\PhysicalDisk(_Total)\Disk Bytes/sec",
                    r"\Network Interface(*)\Bytes Total/sec",
                    r"\GPU Engine(*)\Utilization Percentage",
                ]) {
                    PdhAddEnglishCounterW(c.query, PCWSTR(wide(name).as_ptr()), 0, handle);
                }
            }
        }
        c
    }
    pub fn read(&self) -> Sample {
        let mut values = [None; 5];
        unsafe {
            let mut m = MEMORYSTATUSEX {
                dwLength: size_of::<MEMORYSTATUSEX>() as u32,
                ..Default::default()
            };
            if GlobalMemoryStatusEx(&mut m).is_ok() && m.ullTotalPhys > 0 {
                values[1] =
                    Some(100. * (m.ullTotalPhys - m.ullAvailPhys) as f64 / m.ullTotalPhys as f64);
            }
            if !self.query.is_invalid() && PdhCollectQueryData(self.query) == 0 {
                let [cpu, disk, net, gpu] = self.handles;
                values[0] = single(cpu);
                values[2] = single(disk);
                values[3] = array(net, false);
                values[4] = array(gpu, true);
            }
        }
        Sample {
            at: Instant::now(),
            values,
        }
    }
}
#[test]
fn missing_gpu_does_not_hide_memory() {
    let s = Counters::default().read();
    assert!(s.values[1].is_some_and(|v| (0.0..=100.).contains(&v)));
    assert_eq!(s.values[4], None);
}
#[test]
fn live_counters() {
    let c = Counters::start();
    c.read();
    std::thread::sleep(std::time::Duration::from_millis(300));
    let s = c.read();
    eprintln!("{:?}", s.values);
    assert!(s.values[0].is_some() && s.values[1].is_some());
}
