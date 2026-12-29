//! Opt-in numeric snapshot, wired only after the Studio authorization succeeds.
use crate::monitor::{Metrics, sample_system};
use serde_json::{Value, json};
use std::{
    ptr::{addr_of, null, null_mut},
    sync::{Arc, Mutex},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use tokio::sync::oneshot;
use windows::Win32::NetworkManagement::{IpHelper::*, Ndis::IfOperStatusUp};
use windows_sys::{Win32::System::Performance::*, core::w};

type Counters = (u64, u64, u64);
type Rates = [Option<u64>; 4];
const INTERVAL: Duration = Duration::from_secs(1);
const MAX_AGE: Duration = Duration::from_secs(3);
const MAX_BPS: u64 = (1 << 53) - 1;

#[derive(Default)]
pub(crate) struct Telemetry(Arc<Mutex<Sample>>);

#[derive(Default)]
struct Sample {
    running: bool,
    latest: Option<(Instant, Report)>,
}

#[derive(Clone)]
pub(crate) struct Report {
    cpu: Option<u32>,
    ram: Option<u32>,
    rates: Rates,
}

impl Report {
    pub(crate) fn json(&self, fresh: Option<&Metrics>) -> Value {
        let pct = |n: Option<u32>| n.filter(|&v| v <= 100);
        let temp = |n: Option<u32>| n.filter(|&v| v <= 150);
        let rate = |n: Option<u64>| n.filter(|&v| v <= MAX_BPS);
        let cpu_board = fresh.and_then(|m| m.board.as_ref()).and_then(|board| {
            let wall = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |s| s.as_secs());
            board.fresh(wall).then_some(board.cpu_temp_c).flatten()
        });
        let [rx, tx, read, write] = self.rates;
        json!({
            "cpuPct": pct(fresh.and_then(|m| m.cpu_pct)).or(pct(self.cpu)),
            "ramPct": pct(fresh.and_then(|m| m.ram_pct)).or(pct(self.ram)),
            "gpuPct": pct(fresh.and_then(|m| m.gpu_pct)),
            "gpuTempC": temp(fresh.and_then(|m| m.gpu_temp_c)), "cpuTempC": temp(cpu_board),
            "networkRxBps": rate(rx), "networkTxBps": rate(tx),
            "diskReadBps": rate(read), "diskWriteBps": rate(write)
        })
    }
}

// Project only the existing desktop cache; never start Telemetry::request here.
#[cfg(any(test, feature = "mobile-trust-thermal-owner"))]
pub(crate) fn cached_thermals(fresh: Option<&Metrics>, wall_now: u64) -> Value {
    use crate::history::Metric::{self, *};
    let read = |metric: Metric| fresh.and_then(|sample| metric.live(sample, wall_now));
    json!({
        "cpuPct": read(Cpu).filter(|&n| n <= 100),
        "cpuTempC": read(CpuTemperature).filter(|&n| n <= 150),
        "gpuTempC": read(Temperature).filter(|&n| n <= 150),
        "cpuFanRpm": read(CpuRpm),
        "caseFanMaxRpm": read(CaseRpm),
        "pumpRpm": read(PumpRpm),
    })
}

impl Telemetry {
    pub(crate) fn request(&mut self) -> Option<oneshot::Receiver<Report>> {
        self.request_with(|reply| {
            let mut source = Source::default();
            collect(|| reply.is_closed(), |at| source.sample(at))
        })
    }

    fn request_with(
        &mut self,
        sample: impl FnOnce(&oneshot::Sender<Report>) -> Option<Report> + Send + 'static,
    ) -> Option<oneshot::Receiver<Report>> {
        let mut state = self.0.try_lock().ok()?;
        let (send, receive) = oneshot::channel();
        if let Some((_, report)) = state
            .latest
            .as_ref()
            .filter(|(at, _)| at.elapsed() < INTERVAL)
        {
            let _ = send.send(report.clone());
            return Some(receive);
        }
        if state.running {
            return None;
        }
        state.running = true;
        let cache = self.0.clone();
        // One finite pair per demand, no idle worker, polling, or queued jobs.
        let task = std::thread::Builder::new()
            .name("prisme-mobile-metrics".into())
            .spawn(move || {
                let report = sample(&send).filter(|_| !send.is_closed());
                if let Ok(mut state) = cache.lock() {
                    state.running = false;
                    state.latest = report
                        .as_ref()
                        .map(|sample| (Instant::now(), sample.clone()));
                }
                if let Some(report) = report {
                    let _ = send.send(report);
                }
            });
        if task.is_err() {
            state.running = false;
            return None;
        }
        Some(receive)
    }
}

fn collect(
    cancelled: impl Fn() -> bool,
    mut sample: impl FnMut(Instant) -> Rates,
) -> Option<Report> {
    if cancelled() {
        return None;
    }
    let start = Instant::now();
    let mut base = None;
    let _ = sample_system(&mut base);
    sample(start);
    std::thread::sleep(INTERVAL.saturating_sub(start.elapsed()));
    if cancelled() {
        return None;
    }
    let rates = sample(Instant::now());
    let fallback = sample_system(&mut base);
    Some(Report {
        cpu: fallback.cpu_pct,
        ram: fallback.ram_pct,
        rates,
    })
}

#[derive(Default)]
struct Source {
    network: Option<(Instant, Vec<Counters>)>,
    disk: Option<Option<Disk>>,
}
impl Source {
    fn sample(&mut self, now: Instant) -> Rates {
        let new = interfaces().map(|v| (now, v));
        let [rx, tx] = self
            .network
            .as_ref()
            .zip(new.as_ref())
            .map_or([None; 2], |((then, old), (_, next))| {
                network_rates(old, next, now.duration_since(*then))
            });
        self.network = new;
        let [read, write] = self
            .disk
            .get_or_insert_with(Disk::open)
            .as_mut()
            .map_or([None; 2], |d| d.sample(now));
        [rx, tx, read, write]
    }
}

fn network_rates(old: &[Counters], new: &[Counters], span: Duration) -> [Option<u64>; 2] {
    if old.is_empty() || old.len() != new.len() || span.is_zero() || span > MAX_AGE {
        return [None; 2];
    }
    let totals =
        old.iter()
            .zip(new)
            .try_fold([0u64, 0u64], |[rx, tx], (&(a, x, y), &(b, u, v))| {
                if a != b {
                    return None;
                }
                Some([
                    rx.checked_add(u.checked_sub(x)?)?,
                    tx.checked_add(v.checked_sub(y)?)?,
                ])
            });
    totals.map_or([None; 2], |d| {
        d.map(|n| {
            let rate = u128::from(n) * 1_000_000_000 / span.as_nanos();
            u64::try_from(rate).ok().filter(|&r| r <= MAX_BPS)
        })
    })
}

fn interfaces() -> Option<Vec<Counters>> {
    let mut table = null_mut::<MIB_IF_TABLE2>();
    // SAFETY: GetIfTable2 owns the buffer until FreeMibTable. Only its counted rows are read.
    unsafe {
        if GetIfTable2(&mut table).0 != 0 || table.is_null() {
            return None;
        }
        let count = (*table).NumEntries;
        let out = if count <= 256 {
            let rows = std::slice::from_raw_parts(
                addr_of!((*table).Table).cast::<MIB_IF_ROW2>(),
                count as usize,
            );
            let mut values = rows
                .iter()
                .filter(|r| {
                    // MIB_IF_ROW2 flags: HardwareInterface (bit 0), FilterInterface (bit 1).
                    r.InterfaceAndOperStatusFlags._bitfield & 3 == 1
                        && r.OperStatus == IfOperStatusUp
                        && !matches!(r.Type, IF_TYPE_SOFTWARE_LOOPBACK | IF_TYPE_TUNNEL)
                })
                .map(|r| (r.InterfaceLuid.Value, r.InOctets, r.OutOctets))
                .collect::<Vec<_>>();
            values.sort_unstable_by_key(|v| v.0);
            (!values.is_empty() && values.windows(2).all(|w| w[0].0 < w[1].0)).then_some(values)
        } else {
            None
        };
        FreeMibTable(table.cast());
        out
    }
}

struct Disk {
    query: PDH_HQUERY,
    counters: [PDH_HCOUNTER; 2],
    last: Option<Instant>,
}
impl Disk {
    fn open() -> Option<Self> {
        let mut query = null_mut();
        // SAFETY: zero handles, local system only, fixed read counters with no machine prefix.
        unsafe {
            if PdhOpenQueryW(null(), 0, &mut query) != 0 || query.is_null() {
                return None;
            }
            let mut disk = Self {
                query,
                counters: [null_mut(); 2],
                last: None,
            };
            for (counter, path) in disk.counters.iter_mut().zip([
                w!(r"\PhysicalDisk(_Total)\Disk Read Bytes/sec"),
                w!(r"\PhysicalDisk(_Total)\Disk Write Bytes/sec"),
            ]) {
                if PdhAddEnglishCounterW(query, path, 0, counter) != 0 {
                    *counter = null_mut();
                }
            }
            disk.counters.iter().any(|h| !h.is_null()).then_some(disk)
        }
    }

    fn sample(&mut self, now: Instant) -> [Option<u64>; 2] {
        let before = self.last.take();
        // SAFETY: handles belong to this worker and the formatting union is read as PDH_FMT_LARGE.
        unsafe {
            if PdhCollectQueryData(self.query) != 0 {
                return [None; 2];
            }
            self.last = Some(now);
            if !before.is_some_and(|at| now.duration_since(at) <= MAX_AGE) {
                return [None; 2];
            }
            self.counters.map(|h| {
                if h.is_null() {
                    return None;
                }
                let mut value = std::mem::zeroed::<PDH_FMT_COUNTERVALUE>();
                if PdhGetFormattedCounterValue(h, PDH_FMT_LARGE, null_mut(), &mut value) != 0
                    || !matches!(value.CStatus, PDH_CSTATUS_VALID_DATA | PDH_CSTATUS_NEW_DATA)
                {
                    return None;
                }
                u64::try_from(value.Anonymous.largeValue)
                    .ok()
                    .filter(|&n| n <= MAX_BPS)
            })
        }
    }
}
impl Drop for Disk {
    fn drop(&mut self) {
        unsafe {
            PdhCloseQuery(self.query);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn one_request_gets_two_samples_without_polling() {
        use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
        let mut telemetry = Telemetry::default();
        let samples = Arc::new(AtomicUsize::new(0));
        let calls = samples.clone();
        let first = telemetry
            .request_with(move |reply| {
                collect(
                    || reply.is_closed(),
                    |_| match calls.fetch_add(1, Relaxed) {
                        0 => [None; 4],
                        _ => [Some(0), Some(4), None, Some(2)],
                    },
                )
            })
            .unwrap();
        let read = tokio::time::timeout(Duration::from_secs(3), first)
            .await
            .unwrap()
            .unwrap()
            .json(None);
        assert_eq!(read["networkRxBps"], 0);
        assert_eq!(read["networkTxBps"], 4);
        assert!(read["diskReadBps"].is_null());
        let cached =
            telemetry.request_with(|_| panic!("fresh cache must not collect another sample"));
        assert_eq!(cached.unwrap().await.unwrap().json(None), read);
        assert_eq!(samples.load(Relaxed), 2);
    }

    #[test]
    fn rates_require_the_same_live_physical_interfaces_and_monotonic_counters() {
        let old = [(7, 100, 10), (9, 400, 20)];
        let new = [(7, 120, 14), (9, 540, 20)];
        let span = Duration::from_secs(2);
        assert_eq!(network_rates(&old, &new, span), [Some(80), Some(2)]);
        for changed in [
            &new[..1],
            &[(7, 120, 14), (10, 540, 20)],
            &[(7, 99, 14), (9, 540, 20)],
        ] {
            assert_eq!(network_rates(&old, changed, span), [None; 2]);
        }
        assert_eq!(network_rates(&old, &new, Duration::ZERO), [None; 2]);
        assert_eq!(network_rates(&[], &[], span), [None; 2]);
    }

    #[test]
    fn wire_snapshot_contains_only_bounded_known_aggregates_or_null() {
        let desktop = Metrics {
            cpu_pct: Some(87),
            ram_pct: Some(101),
            gpu_pct: Some(0),
            gpu_temp_c: Some(151),
            ..Metrics::default()
        };
        let fallback = Report {
            cpu: Some(52),
            ram: Some(19),
            rates: [Some(0), None, Some(MAX_BPS + 1), Some(30)],
        };
        assert_eq!(
            fallback.json(Some(&desktop)),
            json!({
                "cpuPct":87, "ramPct":19, "gpuPct":0, "gpuTempC":null, "cpuTempC":null,
                "networkRxBps":0, "networkTxBps":null, "diskReadBps":null, "diskWriteBps":30
            })
        );
    }
}
