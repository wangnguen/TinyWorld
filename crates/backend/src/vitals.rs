//! How busy the computer is: CPU, memory, GPUs, network, and how many frames per second a screen shows. Nothing here
//! needs administrator rights, and it all works on Windows 10 and 11; what a machine does not report is left out.
//!
//! The thread only reads while somebody watches (`Watch::set`).

use crate::activity;
use std::collections::HashMap;
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};
use windows::Wdk::Graphics::Direct3D::{
    D3DKMT_ADAPTER_PERFDATA, D3DKMT_CLOSEADAPTER, D3DKMT_OPENADAPTERFROMGDIDISPLAYNAME, D3DKMT_OPENADAPTERFROMLUID,
    D3DKMT_QUERYADAPTERINFO, D3DKMT_QUERYSTATISTICS, D3DKMT_QUERYSTATISTICS_VIDPNSOURCE, D3DKMTCloseAdapter,
    D3DKMTOpenAdapterFromGdiDisplayName, D3DKMTOpenAdapterFromLuid, D3DKMTQueryAdapterInfo, D3DKMTQueryStatistics,
    KMTQAITYPE_ADAPTERPERFDATA,
};
use windows::Win32::Foundation::{FILETIME, LUID};
use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE, IDXGIFactory1};
use windows::Win32::Graphics::Gdi::{DEVMODEW, ENUM_CURRENT_SETTINGS, EnumDisplaySettingsW};
use windows::Win32::NetworkManagement::IpHelper::{FreeMibTable, GetIfTable2, MIB_IF_ROW2, MIB_IF_TABLE2};
use windows::Win32::NetworkManagement::Ndis::IfOperStatusUp;
use windows::Win32::System::Performance::{
    PDH_FMT_COUNTERVALUE_ITEM_W, PDH_FMT_DOUBLE, PDH_HCOUNTER, PDH_HQUERY, PDH_MORE_DATA, PdhAddEnglishCounterW,
    PdhCloseQuery, PdhCollectQueryData, PdhGetFormattedCounterArrayW, PdhOpenQueryW,
};
use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows::Win32::System::Threading::GetSystemTimes;
use windows::core::{HSTRING, PCWSTR};

/// Time between two readings, and before the first one: rates need a start to compare with.
const EVERY: Duration = Duration::from_secs(1);
const FIRST: Duration = Duration::from_millis(400);
/// With nobody at the computer the numbers change this rarely.
const EVERY_IDLE: Duration = Duration::from_secs(5);
const IDLE_MS: u64 = 5 * 60_000;
/// More GPUs than this do not fit the panel.
const MAX_GPUS: usize = 2;
/// A GPU with less memory of its own borrows from the computer: what it uses there counts.
const OWN_MEMORY: u64 = 512 << 20;

#[derive(Debug, Clone, PartialEq)]
pub struct Gpu {
    /// Short name such as "RTX 3060".
    pub name: String,
    /// Percent of the busiest engine, like Task Manager.
    pub load: f64,
    /// Bytes in use and in total. `None` for a GPU without memory of its own.
    pub memory: Option<(u64, u64)>,
    /// °C, if the driver tells.
    pub temperature: Option<f64>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Vitals {
    /// Percent.
    pub cpu: f64,
    /// Bytes in use and in total.
    pub memory: (u64, u64),
    pub gpus: Vec<Gpu>,
    /// New pictures the watched screen showed per second. A still screen shows none.
    pub fps: Option<f64>,
    /// Hz of that screen.
    pub refresh: Option<u32>,
    /// Bytes per second.
    pub down: f64,
    pub up: f64,
}

/// Turns the readings on for a screen, and off.
pub struct Watch(Sender<Option<String>>);

impl Watch {
    /// Reads for the screen `display` (such as `\\.\DISPLAY1`); `None` stops.
    pub fn set(&self, display: Option<String>) {
        let _ = self.0.send(display);
    }
}

/// Starts the thread, which waits for `Watch::set`. `send` gets every reading.
pub fn spawn(send: impl Fn(Vitals) + Send + 'static) -> Watch {
    let (tx, rx) = mpsc::channel::<Option<String>>();
    std::thread::spawn(move || {
        let mut next = rx.recv();
        while let Ok(wanted) = next {
            let Some(display) = wanted else {
                next = rx.recv();
                continue;
            };
            let mut sampler = Sampler::new(&display);
            let mut wait = FIRST;
            next = loop {
                match rx.recv_timeout(wait) {
                    Ok(change) => break Ok(change),
                    Err(RecvTimeoutError::Disconnected) => return,
                    Err(RecvTimeoutError::Timeout) => {}
                }
                send(sampler.read());
                let idle = activity::idle_ms().is_some_and(|ms| ms > IDLE_MS);
                wait = if idle { EVERY_IDLE } else { EVERY };
            };
        }
    });
    Watch(tx)
}

struct Adapter {
    luid: LUID,
    name: String,
    /// Bytes of its own.
    memory: u64,
}

struct Sampler {
    adapters: Vec<Adapter>,
    counters: Option<Counters>,
    /// Adapter and number of the screen's picture source.
    source: Option<(LUID, u32)>,
    display: HSTRING,
    at: Instant,
    cpu: Option<(u64, u64)>,
    frames: Option<u32>,
    traffic: Option<(u64, u64)>,
}

impl Sampler {
    fn new(display: &str) -> Self {
        let source = source(display);
        let mut counters = Counters::open();
        if let Some(counters) = &mut counters {
            counters.collect();
        }
        Self {
            adapters: adapters(),
            counters,
            source,
            display: HSTRING::from(display),
            at: Instant::now(),
            cpu: cpu_times(),
            frames: source.and_then(frames),
            traffic: traffic(),
        }
    }

    fn read(&mut self) -> Vitals {
        let seconds = self.at.elapsed().as_secs_f64().max(0.001);
        self.at = Instant::now();
        let (cpu, frames, traffic) = (cpu_times(), self.source.and_then(frames), traffic());
        let load = match (std::mem::replace(&mut self.cpu, cpu), cpu) {
            (Some(before), Some(now)) => cpu_load(before, now),
            _ => 0.0,
        };
        // A driver restart starts the counters again, which must not look like billions of frames.
        let shown = std::mem::replace(&mut self.frames, frames)
            .zip(frames)
            .and_then(|(before, now)| now.checked_sub(before));
        let (down, up) = std::mem::replace(&mut self.traffic, traffic)
            .zip(traffic)
            .map_or((0, 0), |(before, now)| {
                (now.0.saturating_sub(before.0), now.1.saturating_sub(before.1))
            });
        Vitals {
            cpu: load,
            memory: memory(),
            gpus: self.gpus(),
            fps: shown.map(|frames| f64::from(frames) / seconds),
            refresh: refresh_rate(&self.display),
            down: down as f64 / seconds,
            up: up as f64 / seconds,
        }
    }

    fn gpus(&mut self) -> Vec<Gpu> {
        let Some(counters) = &mut self.counters else {
            return Vec::new();
        };
        counters.collect();
        let loads = busiest(&counters.values(counters.engines));
        let used = by_adapter(&counters.values(counters.dedicated));
        self.adapters
            .iter()
            .map(|adapter| {
                let key = luid_key(adapter.luid);
                Gpu {
                    name: adapter.name.clone(),
                    load: loads.get(&key).copied().unwrap_or(0.0).clamp(0.0, 100.0),
                    memory: (adapter.memory >= OWN_MEMORY)
                        .then(|| (used.get(&key).copied().unwrap_or(0.0) as u64, adapter.memory)),
                    temperature: temperature(adapter.luid),
                }
            })
            .collect()
    }
}

/// The performance counters of Windows for the GPUs (Windows 10 1709 and newer).
struct Counters {
    query: PDH_HQUERY,
    engines: PDH_HCOUNTER,
    dedicated: PDH_HCOUNTER,
}

impl Counters {
    fn open() -> Option<Self> {
        let mut query = PDH_HQUERY::default();
        // SAFETY: writes the handle to the local `query`, which `Drop` closes.
        if unsafe { PdhOpenQueryW(PCWSTR::null(), 0, &mut query) } != 0 {
            return None;
        }
        let mut counters = Self {
            query,
            engines: PDH_HCOUNTER::default(),
            dedicated: PDH_HCOUNTER::default(),
        };
        let add = |path: &str, counter: &mut PDH_HCOUNTER| {
            // SAFETY: `query` is open and `counter` outlives the call.
            unsafe { PdhAddEnglishCounterW(query, &HSTRING::from(path), 0, counter) == 0 }
        };
        let engines = add(r"\GPU Engine(*)\Utilization Percentage", &mut counters.engines);
        // Without this one only the memory is missing; `values` then finds nothing.
        add(r"\GPU Adapter Memory(*)\Dedicated Usage", &mut counters.dedicated);
        engines.then_some(counters)
    }

    fn collect(&mut self) {
        // SAFETY: `query` is open.
        unsafe { PdhCollectQueryData(self.query) };
    }

    /// Every instance of `counter` with its value.
    fn values(&self, counter: PDH_HCOUNTER) -> Vec<(String, f64)> {
        if counter.is_invalid() {
            return Vec::new();
        }
        let format = PDH_FMT_DOUBLE;
        let (mut size, mut count) = (0u32, 0u32);
        // SAFETY: without a buffer the call only writes the needed size and the count.
        if unsafe { PdhGetFormattedCounterArrayW(counter, format, &mut size, &mut count, None) } != PDH_MORE_DATA {
            return Vec::new();
        }
        // u64 for the alignment of the items; the names follow behind them in the same buffer.
        let mut buffer = vec![0u64; (size as usize).div_ceil(8)];
        let items = buffer.as_mut_ptr().cast::<PDH_FMT_COUNTERVALUE_ITEM_W>();
        // SAFETY: `buffer` holds `size` bytes and is aligned for the items.
        if unsafe { PdhGetFormattedCounterArrayW(counter, format, &mut size, &mut count, Some(items)) } != 0 {
            return Vec::new();
        }
        // SAFETY: the call wrote `count` items to the start of `buffer`, which lives on; asking for doubles fills
        // `doubleValue`, and `szName` points to a terminated string in `buffer`.
        unsafe { std::slice::from_raw_parts(items, count as usize) }
            .iter()
            .filter(|item| item.FmtValue.CStatus <= 1)
            .filter_map(|item| unsafe { Some((item.szName.to_string().ok()?, item.FmtValue.Anonymous.doubleValue)) })
            .collect()
    }
}

impl Drop for Counters {
    fn drop(&mut self) {
        // SAFETY: `query` is open and not used again.
        unsafe { PdhCloseQuery(self.query) };
    }
}

/// How the counters name an adapter: `luid_0x00000000_0x000144C7`.
fn luid_key(luid: LUID) -> String {
    format!("luid_0x{:08X}_0x{:08X}", luid.HighPart, luid.LowPart)
}

/// The adapter in the name of a counter such as `pid_18200_luid_0x00000000_0x000141A4_phys_0_eng_0_engtype_3D`, and the
/// engine behind it.
fn adapter_in(name: &str) -> Option<(&str, &str)> {
    let from = &name[name.find("luid_")?..];
    let end = from.match_indices('_').nth(2).map_or(from.len(), |(at, _)| at);
    Some((&from[..end], &from[end..]))
}

/// The load of each adapter: its engines work side by side, and every process has its share of an engine.
fn busiest(engines: &[(String, f64)]) -> HashMap<String, f64> {
    let mut sums: HashMap<(&str, &str), f64> = HashMap::new();
    for (name, value) in engines {
        if let Some(engine) = adapter_in(name) {
            *sums.entry(engine).or_default() += value;
        }
    }
    let mut loads: HashMap<String, f64> = HashMap::new();
    for ((adapter, _), sum) in sums {
        let load = loads.entry(adapter.to_owned()).or_default();
        *load = load.max(sum);
    }
    loads
}

fn by_adapter(values: &[(String, f64)]) -> HashMap<String, f64> {
    let mut sums: HashMap<String, f64> = HashMap::new();
    for (name, value) in values {
        if let Some((adapter, _)) = adapter_in(name) {
            *sums.entry(adapter.to_owned()).or_default() += value;
        }
    }
    sums
}

/// The GPUs, the one with the most memory of its own last, below the one that usually draws the desktop.
fn adapters() -> Vec<Adapter> {
    let mut found: Vec<Adapter> = Vec::new();
    // SAFETY: plain COM calls; the descriptions are copied out.
    unsafe {
        let Ok(factory) = CreateDXGIFactory1::<IDXGIFactory1>() else {
            return found;
        };
        for i in 0.. {
            let Ok(adapter) = factory.EnumAdapters1(i) else { break };
            let Ok(about) = adapter.GetDesc1() else { continue };
            // Remote sessions list the same GPU more than once.
            let known = found.iter().any(|a| a.luid == about.AdapterLuid);
            if known || about.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 != 0 {
                continue;
            }
            let end = about
                .Description
                .iter()
                .position(|c| *c == 0)
                .unwrap_or(about.Description.len());
            found.push(Adapter {
                luid: about.AdapterLuid,
                name: short_name(&String::from_utf16_lossy(&about.Description[..end])),
                memory: about.DedicatedVideoMemory as u64,
            });
        }
    }
    found.sort_by_key(|adapter| std::cmp::Reverse(adapter.memory));
    found.truncate(MAX_GPUS);
    found.reverse();
    found
}

/// "NVIDIA GeForce RTX 3060 Laptop GPU" is "RTX 3060"; empty when only the maker is left.
fn short_name(name: &str) -> String {
    const NOISE: [&str; 9] = [
        "nvidia", "geforce", "intel", "amd", "ati", "radeon", "graphics", "laptop", "gpu",
    ];
    let plain = name.replace("(R)", " ").replace("(TM)", " ").replace("(C)", " ");
    let words: Vec<&str> = plain
        .split_whitespace()
        .filter(|word| !NOISE.contains(&word.to_lowercase().as_str()))
        .collect();
    words.join(" ")
}

/// °C as the driver tells Windows (Windows 10 1803 and newer), which Task Manager shows too.
fn temperature(luid: LUID) -> Option<f64> {
    let mut open = D3DKMT_OPENADAPTERFROMLUID {
        AdapterLuid: luid,
        ..Default::default()
    };
    let mut data = D3DKMT_ADAPTER_PERFDATA::default();
    // SAFETY: the structures live through the calls, the size belongs to `data`, and the adapter is closed again.
    unsafe {
        if D3DKMTOpenAdapterFromLuid(&mut open).is_err() {
            return None;
        }
        let mut query = D3DKMT_QUERYADAPTERINFO {
            hAdapter: open.hAdapter,
            Type: KMTQAITYPE_ADAPTERPERFDATA,
            pPrivateDriverData: (&raw mut data).cast(),
            PrivateDriverDataSize: size_of::<D3DKMT_ADAPTER_PERFDATA>() as u32,
        };
        let read = D3DKMTQueryAdapterInfo(&mut query);
        let _ = D3DKMTCloseAdapter(&D3DKMT_CLOSEADAPTER {
            hAdapter: open.hAdapter,
        });
        // Tenths of a degree, 0 when the driver does not know.
        (read.is_ok() && data.Temperature > 0).then(|| f64::from(data.Temperature) / 10.0)
    }
}

/// Where the pictures of the screen `display` come from.
fn source(display: &str) -> Option<(LUID, u32)> {
    let mut open = D3DKMT_OPENADAPTERFROMGDIDISPLAYNAME::default();
    let name: Vec<u16> = display.encode_utf16().collect();
    if name.is_empty() || name.len() >= open.DeviceName.len() {
        return None;
    }
    open.DeviceName[..name.len()].copy_from_slice(&name);
    // SAFETY: the name is terminated by the zeros behind it, and the adapter is closed again.
    unsafe {
        if D3DKMTOpenAdapterFromGdiDisplayName(&mut open).is_err() {
            return None;
        }
        let _ = D3DKMTCloseAdapter(&D3DKMT_CLOSEADAPTER {
            hAdapter: open.hAdapter,
        });
    }
    Some((open.AdapterLuid, open.VidPnSourceId))
}

/// Pictures the screen has shown so far. The counters of DWM do not move on Windows 11, and following a single app needs
/// administrator rights, so this asks the graphics driver interface, which counts for the whole screen.
fn frames((adapter, id): (LUID, u32)) -> Option<u32> {
    let mut query = D3DKMT_QUERYSTATISTICS {
        Type: D3DKMT_QUERYSTATISTICS_VIDPNSOURCE,
        AdapterLuid: adapter,
        ..Default::default()
    };
    query.Anonymous.QueryVidPnSource.VidPnSourceId = id;
    // SAFETY: `query` lives through the call, which fills the result that belongs to `Type`. It is passed as a mutable
    // pointer because the call writes to it.
    unsafe {
        if D3DKMTQueryStatistics((&raw mut query).cast_const()).is_err() {
            return None;
        }
        Some(query.QueryResult.VidPnSourceInformation.GlobalInformation.Frame)
    }
}

fn refresh_rate(display: &HSTRING) -> Option<u32> {
    let mut mode = DEVMODEW {
        dmSize: size_of::<DEVMODEW>() as u16,
        ..Default::default()
    };
    // SAFETY: `mode` tells its size and outlives the call.
    let read = unsafe { EnumDisplaySettingsW(display, ENUM_CURRENT_SETTINGS, &mut mode) }.as_bool();
    // 0 and 1 stand for the default of the hardware.
    (read && mode.dmDisplayFrequency > 1).then_some(mode.dmDisplayFrequency)
}

/// Time without work and time in total, summed over all processors.
fn cpu_times() -> Option<(u64, u64)> {
    let [mut idle, mut kernel, mut user] = [FILETIME::default(); 3];
    // SAFETY: writes to the three local values.
    unsafe { GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)) }.ok()?;
    let ticks = |time: FILETIME| u64::from(time.dwHighDateTime) << 32 | u64::from(time.dwLowDateTime);
    // Kernel time includes the idle time.
    Some((ticks(idle), ticks(kernel) + ticks(user)))
}

fn cpu_load(before: (u64, u64), now: (u64, u64)) -> f64 {
    let (idle, total) = (now.0.saturating_sub(before.0), now.1.saturating_sub(before.1));
    if total == 0 {
        return 0.0;
    }
    (100.0 * (1.0 - idle as f64 / total as f64)).clamp(0.0, 100.0)
}

/// Bytes of memory in use and in total; zeros if Windows does not tell.
pub fn memory() -> (u64, u64) {
    let mut status = MEMORYSTATUSEX {
        dwLength: size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    // SAFETY: `status` tells its size and outlives the call.
    if unsafe { GlobalMemoryStatusEx(&mut status) }.is_err() {
        return (0, 0);
    }
    (status.ullTotalPhys - status.ullAvailPhys, status.ullTotalPhys)
}

/// Bytes received and sent by the real network cards. VPNs and virtual switches would count the same traffic again.
fn traffic() -> Option<(u64, u64)> {
    let mut table: *mut MIB_IF_TABLE2 = std::ptr::null_mut();
    // SAFETY: on success `table` points to `NumEntries` rows, read before it is freed.
    unsafe {
        if GetIfTable2(&mut table).is_err() || table.is_null() {
            return None;
        }
        let rows = std::slice::from_raw_parts(
            (&raw const (*table).Table).cast::<MIB_IF_ROW2>(),
            (*table).NumEntries as usize,
        );
        let sums = rows
            .iter()
            // Bit 0: hardware interface.
            .filter(|row| row.InterfaceAndOperStatusFlags._bitfield & 1 != 0 && row.OperStatus == IfOperStatusUp)
            .fold((0u64, 0u64), |(down, up), row| {
                (down + row.InOctets, up + row.OutOctets)
            });
        FreeMibTable(table.cast());
        Some(sums)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_gpu_is_as_busy_as_its_busiest_engine() {
        let engine = |pid: u32, luid: &str, engine: &str, load: f64| {
            (format!("pid_{pid}_luid_0x00000000_0x{luid}_phys_0_eng_{engine}"), load)
        };
        let loads = busiest(&[
            engine(1, "000141A4", "0_engtype_3D", 30.0),
            engine(2, "000141A4", "0_engtype_3D", 25.0),
            engine(1, "000141A4", "4_engtype_VideoDecode", 40.0),
            engine(2, "000144C7", "0_engtype_3D", 5.0),
            ("something else".into(), 99.0),
        ]);
        let luid = |low| {
            luid_key(LUID {
                LowPart: low,
                HighPart: 0,
            })
        };
        assert_eq!(loads[&luid(0x141a4)], 55.0);
        assert_eq!(loads[&luid(0x144c7)], 5.0);
        assert_eq!(loads.len(), 2);
        let memory = by_adapter(&[("luid_0x00000000_0x000144C7_phys_0".into(), 7.0)]);
        assert_eq!(memory[&luid(0x144c7)], 7.0);
    }

    #[test]
    fn names_fit_the_panel() {
        for (long, short) in [
            ("NVIDIA GeForce RTX 3060 Laptop GPU", "RTX 3060"),
            ("Intel(R) Iris(R) Xe Graphics", "Iris Xe"),
            ("Intel(R) UHD Graphics 770", "UHD 770"),
            ("AMD Radeon RX 7800 XT", "RX 7800 XT"),
            ("AMD Radeon(TM) Graphics", ""),
        ] {
            assert_eq!(short_name(long), short);
        }
    }

    #[test]
    fn the_cpu_works_whenever_it_is_not_idle() {
        assert_eq!(cpu_load((100, 1000), (175, 1100)), 25.0);
        assert_eq!(cpu_load((100, 1000), (100, 1000)), 0.0);
    }

    #[test]
    fn this_computer_can_be_read() {
        let mut sampler = Sampler::new(r"\\.\DISPLAY1");
        std::thread::sleep(Duration::from_millis(300));
        let started = Instant::now();
        let vitals = sampler.read();
        println!("{vitals:#?} in {:?}", started.elapsed());
        assert!((0.0..=100.0).contains(&vitals.cpu));
        assert!(vitals.memory.0 > 0 && vitals.memory.0 < vitals.memory.1);
        assert!(vitals.gpus.iter().all(|gpu| (0.0..=100.0).contains(&gpu.load)));
    }

    #[test]
    fn a_screen_that_does_not_exist_has_no_frames() {
        assert!(source("").is_none() && source(r"\\.\DISPLAY99").is_none());
        assert!(source(&"x".repeat(40)).is_none());
    }
}
