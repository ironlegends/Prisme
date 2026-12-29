//! Standalone Windows test, never linked into Prisme. No hardware or network.
//! Run: rustc --edition 2024 --test tools/tests/cooling_supervisor_mock.rs -o mock.exe
//! Optional owned temporary-file roundtrip: cargo test --test cooling-supervisor-mock --features cooling-lab
//! A separate virtual owner can outlive the supervisor during a lost ACK.
//! No proof of recovery after loss of that owner, driver hang or competing software.
#[path = "../../src/cooling/pilot.rs"]
mod pilot;
use pilot::sweep::CalibrationBackend;
use pilot::{Backend, Fault, Feedback, Grant, Mode, Pilot, Purpose};
#[path = "../../src/cooling/calibration/curve.rs"]
mod calibration_curve;
#[cfg(feature = "cooling-lab")]
#[path = "cooling_supervisor_mock/profile.rs"]
mod sim_profile;
use std::{
    ffi::c_void,
    io::{self, Read, Write},
    os::windows::{
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
        process::CommandExt,
    },
    process::{Child, Command, Stdio},
    ptr::null_mut,
    rc::Rc,
    thread::sleep,
    time::{Duration, Instant},
};

const PREFIX: &str = r"Local\PrismeCoolingMock.";

#[link(name = "kernel32")]
unsafe extern "system" {
    fn CreateMutexW(a: *const c_void, own: i32, name: *const u16) -> *mut c_void;
    fn PeekNamedPipe(
        pipe: *mut c_void,
        buf: *mut c_void,
        size: u32,
        read: *mut u32,
        available: *mut u32,
        left: *mut u32,
    ) -> i32;
}

fn lock(name: &str) -> io::Result<Option<OwnedHandle>> {
    if !name.strip_prefix(PREFIX).is_some_and(|id| {
        !id.is_empty()
            && id.len() < 64
            && id.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'.')
    }) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "mock lease namespace",
        ));
    }
    let wide: Vec<_> = name.encode_utf16().chain([0]).collect();
    // SAFETY: valid wide name, default ACL, non-inheritable handle.
    let h = unsafe { CreateMutexW(std::ptr::null(), 0, wide.as_ptr()) };
    let last = io::Error::last_os_error();
    if h.is_null() {
        return Err(last);
    }
    // Object lifetime, not mutex ownership. Opening an existing object loses.
    Ok((last.raw_os_error() != Some(183)).then_some(unsafe { OwnedHandle::from_raw_handle(h) }))
}

struct Peer(Child, Rc<()>, bool);
impl Peer {
    fn start(role: &str, name: &str) -> Self {
        Self(
            Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "peer_entry", "--nocapture"])
                .env("PRISME_FAN_TEST_PEER", role)
                .env("PRISME_FAN_TEST_LEASE", name)
                .stdin(Stdio::piped())
                .stdout(Stdio::null())
                .stderr(Stdio::piped())
                .creation_flags(0x0800_0000) // CREATE_NO_WINDOW
                .spawn()
                .unwrap(),
            Rc::new(()),
            false,
        )
    }

    fn available(&self) -> io::Result<bool> {
        let mut len = 0;
        let p = self.0.stderr.as_ref().unwrap().as_raw_handle();
        // SAFETY: private std child pipe; no other reader can consume bytes.
        if unsafe { PeekNamedPipe(p, null_mut(), 0, null_mut(), &mut len, null_mut()) } == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(len > 0)
    }

    fn byte(&mut self) -> io::Result<Option<u8>> {
        if !self.available()? {
            return Ok(None);
        }
        let mut b = [0];
        self.0.stderr.as_mut().unwrap().read_exact(&mut b)?;
        Ok(Some(b[0]))
    }
}

impl Drop for Peer {
    fn drop(&mut self) {
        // Only the exact process handle created by start(), never by PID/name.
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Tick {
    Pending,
    Issued,
    Exited,
    Expired,
    Rejected,
    Transport,
    RestoreCritical,
}

enum Endpoint {
    Supervisor,
    Owner,
}

#[derive(Default)]
struct Fake {
    endpoint: Option<Endpoint>,
    name: String,
    lock: Option<OwnedHandle>,
    manual: [Option<u8>; 2],
    resets: [u8; 2],
    fail: Option<usize>,
    stale: bool,
    coupled: bool,
    restore_read: &'static str,
    epoch: u64,
    expires: Option<Instant>,
    fenced: Option<Instant>,
    source: u64,
    switch_during_read: bool,
    last_manual: Option<Instant>,
    tach: Option<(Instant, u16)>,
    spin: Option<Spin>,
    on_issue: Option<std::sync::mpsc::Sender<()>>,
    cancel_on_read: Option<std::sync::mpsc::Sender<()>>,
}

struct Spin {
    at: Instant,
    period: Duration,
    issued: Instant,
    spinning: bool,
    stall: u8,
    idle_rpm: u16,
    cancel: bool,
    requests: Vec<(u8, Instant)>,
}

impl<const N: usize> Backend<N> for Fake {
    fn now(&self) -> Instant {
        self.spin.as_ref().map_or_else(Instant::now, |s| s.at)
    }
    fn acquire(&mut self, purpose: Purpose, deadline: Instant) -> Option<Grant> {
        use std::sync::atomic::{AtomicU64, Ordering};
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let case_fan = N == 1
            && !self.coupled
            && (self.spin.is_some()
                || self.endpoint.is_some() && matches!(purpose, Purpose::Trial));
        if self.lock.is_some() || matches!(purpose, Purpose::CaseCalibration) && !case_fan {
            return None;
        }
        self.lock = Some(lock(&self.name).ok()??);
        self.epoch = NEXT.fetch_add(1, Ordering::Relaxed);
        self.expires = Some(deadline);
        self.fenced = None;
        Some(Grant {
            actuator: self.epoch,
            tach_source: self.source,
            bounds: [30, if self.spin.is_some() { 70 } else { 100 }],
            case_fan,
        })
    }
    fn read(&mut self) -> Option<Feedback<N>> {
        if let Some(cancel) = self.cancel_on_read.take() {
            cancel.send(()).unwrap();
        }
        if self.restore_read == "missing" && self.manual[0].is_some() {
            return None;
        }
        if self.fenced.is_some() && self.manual[0].is_none() {
            if let Some(spin) = &mut self.spin {
                spin.at += spin.period;
                spin.spinning = true; // simulated autonomous cooling restarted
            } else {
                sleep(Duration::from_millis(1));
            }
        }
        // A trial reads immediately after the command. A sweep already
        // advances the simulated clock by a tick before its first reading.
        if let Some(spin) = &mut self.spin
            && self.manual[0].is_some()
            && spin.at == spin.issued
        {
            spin.at += Duration::from_millis(1);
        }
        if self.restore_read == "slowread" && self.fenced.is_none() {
            self.spin.as_mut().unwrap().at += Duration::from_millis(510);
        }
        // A second read without a tick is the independent preflight for
        // the next plateau. Simulate a fresh loss of drive at that point.
        if self.restore_read == "drift"
            && self.manual[0].is_some()
            && let Some(spin) = &mut self.spin
            && self.last_manual.replace(spin.at) == Some(spin.at)
        {
            spin.at += Duration::from_millis(1);
            self.manual[0] = Some(0);
        }
        let now = <Self as Backend<N>>::now(self);
        if self.switch_during_read {
            self.restore_read = "replaced";
        }
        let duty = self.manual[0].unwrap_or(40);
        let reading = self.spin.as_ref().map_or(1122, |s| {
            if s.spinning {
                u16::from(duty) * 30
            } else {
                s.idle_rpm
            }
        });
        let (stamp, rpm) = self.tach.unwrap_or((now, reading));
        Some(Feedback {
            source: self.source,
            tach: (
                if self.stale {
                    now - Duration::from_secs(2)
                } else {
                    stamp
                },
                std::array::from_fn(|i| if i == 0 { rpm } else { 1253 }),
            ),
            thermal: (now, 42),
            target: if self.restore_read == "wrongtarget" && self.manual[0].is_some() {
                duty + 1
            } else {
                duty
            },
            output: match (self.restore_read, self.fenced) {
                ("fixed47", Some(_)) => (now, 47),
                ("unpowered", Some(_)) => (now, 0),
                ("low", Some(_)) => (now, 29),
                ("cachedoutput", Some(at)) => (at, duty),
                ("futureoutput", Some(_)) => (now + Duration::from_millis(1), duty),
                ("invalidoutput", Some(_)) => (now, 101),
                ("wrongoutput", None) if self.manual[0].is_some() => (now, duty - 1),
                _ => (now, duty),
            },
        })
    }
    fn modes(&mut self) -> (u64, [Mode; N], Instant) {
        let policy = std::array::from_fn(|i| {
            if self.manual[i].is_some() {
                Mode::Manual
            } else {
                Mode::Auto
            }
        });
        let now = <Self as Backend<N>>::now(self);
        match (self.restore_read, self.fenced) {
            ("oldmode", None) if self.manual[0].is_none() => {
                (self.epoch, policy, now - Duration::from_millis(490))
            }
            ("fixed47", Some(_)) => (self.epoch, [Mode::Manual; N], now),
            ("unverified", Some(_)) => (self.epoch, [Mode::Unknown; N], now),
            ("cachedauto", Some(old)) => (self.epoch, policy, old),
            ("wrongdevice", Some(_)) | ("replaced", _) => (0, policy, now),
            _ => (self.epoch, policy, now),
        }
    }
    fn set_first(&mut self, actuator: u64, pct: u8, deadline: Instant) -> bool {
        if actuator != self.epoch
            || self.expires.is_none_or(|e| deadline > e)
            || self.restore_read == "replaced"
            || <Self as Backend<N>>::now(self) >= deadline
            || self.lock.is_none()
            || self.fenced.is_some()
        {
            return false;
        }
        if matches!(self.endpoint, Some(Endpoint::Supervisor)) {
            // Private child pipe bound by the owner to this lease only. ACK never arrives.
            io::stderr().write_all(&[pct]).unwrap();
            let _ = io::stdin().read_exact(&mut [0]);
            return false;
        }
        self.manual[0] = Some(pct);
        if let Some(sent) = &self.on_issue {
            sent.send(()).unwrap();
        }
        if let Some(spin) = &mut self.spin {
            spin.issued = spin.at;
            spin.requests.push((pct, spin.at));
            if self.restore_read == "oldmode" {
                spin.at += Duration::from_millis(20);
            }
            if self.restore_read == "lateack" {
                spin.at = deadline;
            }
        }
        if self.coupled {
            self.manual[1] = Some(pct);
        }
        true
    }
    fn fence(&mut self, actuator: u64) -> bool {
        if actuator != self.epoch || self.lock.is_none() || self.restore_read == "replaced" {
            return false;
        }
        self.fenced = Some(<Self as Backend<N>>::now(self));
        if self.restore_read == "slowfence" {
            self.spin.as_mut().unwrap().at += Duration::from_millis(460);
        }
        true
    }
    fn reset(&mut self, actuator: u64, channel: usize) -> bool {
        assert!(self.fenced.is_some() && actuator == self.epoch && self.restore_read != "replaced");
        self.resets[channel] += 1;
        if self.restore_read == "slowreset" {
            self.spin.as_mut().unwrap().at += Duration::from_millis(460);
        }
        if self.fail != Some(channel) {
            self.manual[channel] = None;
        }
        true // the fixture can ACK a reset and still be manual
    }
    fn release(&mut self, actuator: u64) -> bool {
        assert_eq!(actuator, self.epoch);
        self.lock.take().is_some()
    }
}

impl CalibrationBackend for Fake {
    fn tick(&mut self, _: Instant) -> bool {
        let s = self.spin.as_mut().unwrap();
        s.at += s.period;
        if s.at.duration_since(s.issued) >= Duration::from_millis(100) {
            let duty = self.manual[0].unwrap();
            s.spinning = duty >= if s.spinning { s.stall } else { 50 };
        }
        !s.cancel
    }
}

struct Broker<const N: usize> {
    pilot: Pilot<Fake, N>,
    client: Option<Rc<()>>,
}

impl<const N: usize> Default for Broker<N> {
    fn default() -> Self {
        Self {
            pilot: Pilot::new(Fake::default()),
            client: None,
        }
    }
}

impl<const N: usize> Broker<N> {
    fn admit(&mut self, name: &str, peer: &mut Peer, ttl: Duration) -> bool {
        if self.client.is_some() || peer.2 {
            return false;
        }
        self.pilot.fixture().name = name.into();
        if self.pilot.begin(ttl).is_err() {
            return false;
        }
        peer.2 = true;
        self.client = Some(Rc::clone(&peer.1));
        true
    }
    fn stop(&mut self, reason: Tick) -> Tick {
        self.client = None; // fence the peer before touching the actuator
        if self.pilot.stop().is_err() {
            Tick::RestoreCritical
        } else {
            reason
        }
    }
    fn tick(&mut self, peer: &mut Peer) -> Tick {
        if !self.client.as_ref().is_some_and(|c| Rc::ptr_eq(c, &peer.1)) {
            return Tick::Rejected;
        }
        if !matches!(peer.0.try_wait(), Ok(None)) {
            return self.stop(Tick::Exited);
        }
        match self.pilot.check() {
            Ok(_) => (),
            Err(Fault::Expired) => return self.stop(Tick::Expired),
            Err(Fault::RestoreCritical) => return self.stop(Tick::RestoreCritical),
            _ => return self.stop(Tick::Transport),
        }
        match peer.byte() {
            Ok(None) => Tick::Pending,
            Ok(Some(43)) if matches!(peer.0.try_wait(), Ok(None)) => match self.pilot.command() {
                Ok(()) => Tick::Issued,
                Err(Fault::RestoreCritical) => self.stop(Tick::RestoreCritical),
                _ => self.stop(Tick::Transport),
            },
            _ => self.stop(Tick::Transport),
        }
    }
}

fn eventually(mut test: impl FnMut() -> bool) {
    let end = Instant::now() + Duration::from_secs(5);
    while !test() {
        assert!(Instant::now() < end, "fixture timed out");
        sleep(Duration::from_millis(5));
    }
}
fn namespace(suffix: &str) -> String {
    format!("{PREFIX}{}.{suffix}", std::process::id())
}
fn ready(peer: &Peer) {
    eventually(|| peer.available().unwrap_or(false));
}

#[test]
fn peer_entry() {
    let Ok(role) = std::env::var("PRISME_FAN_TEST_PEER") else {
        return;
    };
    let name = std::env::var("PRISME_FAN_TEST_LEASE").unwrap();
    match role.as_str() {
        "busy" | "free" => assert_eq!(lock(&name).unwrap().is_some(), role == "free"),
        "supervisor" => {
            let mut p = Pilot::<_, 1>::new(Fake {
                name: namespace("child"),
                endpoint: Some(Endpoint::Supervisor),
                ..Fake::default()
            });
            p.begin(Duration::from_secs(4)).unwrap();
            let _ = p.command();
        }
        "worker" => {
            io::stderr().write_all(&[43]).unwrap();
            // A stalled worker can really send another message after revocation.
            io::stdin().read_exact(&mut [0]).unwrap();
            io::stderr().write_all(&[46]).unwrap();
            let _ = io::stdin().read_exact(&mut [0]);
        }
        _ => panic!("test roles only"),
    }
}

#[test]
fn independent_owner_restores_one_fan_when_supervisor_dies_before_ack() {
    let name = namespace("handoff");
    let mut owner = Broker::<1>::default();
    owner.pilot.fixture().endpoint = Some(Endpoint::Owner);
    let mut peer = Peer::start("supervisor", &name);
    assert!(owner.admit(&name, &mut peer, Duration::from_secs(4)));
    ready(&peer);
    assert_eq!(owner.tick(&mut peer), Tick::Issued);
    assert_eq!(owner.pilot.fixture().manual, [Some(43), None]);
    peer.0.kill().unwrap();
    assert!(!peer.0.wait().unwrap().success());
    assert_eq!(owner.tick(&mut peer), Tick::Exited);
    assert_eq!(owner.pilot.fixture().resets, [1, 0]);
    assert_eq!(owner.pilot.fixture().manual, [None; 2]);
    assert!(lock(&name).unwrap().is_some());
}

#[test]
fn owner_recovers_without_client_polling() {
    use std::sync::mpsc::channel;
    for (case, expected) in [
        ("exit", Fault::ClientLost),
        ("stalled", Fault::Expired),
        ("cancel", Fault::Cancelled),
        ("disconnected", Fault::Cancelled),
        ("unconfirmed", Fault::RestoreCritical),
        ("precancel", Fault::Cancelled),
        ("duringread", Fault::Cancelled),
        ("preexit", Fault::ClientLost),
    ] {
        let name = namespace(case);
        let mut peer = Peer::start("supervisor", &name);
        ready(&peer);
        assert_eq!(peer.byte().unwrap(), Some(43));
        let (sent, issued) = channel();
        let (stop, operator) = channel();
        let mut owner = Pilot::<_, 1>::new(Fake {
            name: name.clone(),
            endpoint: Some(Endpoint::Owner),
            on_issue: Some(sent),
            cancel_on_read: (case == "duringread").then(|| stop.clone()),
            restore_read: if case == "unconfirmed" {
                "unverified"
            } else {
                ""
            },
            ..Fake::default()
        });
        if case == "precancel" {
            stop.send(()).unwrap();
        }
        let mut input = peer.0.stdin.take().unwrap();
        if case == "preexit" {
            peer.0.kill().unwrap();
            peer.0.wait().unwrap();
        }
        // Only the synthetic client and operator are on this thread. Neither
        // has access to the owner or calls check(), stop() or reset().
        let signal = std::thread::spawn(move || {
            if issued.recv_timeout(Duration::from_secs(2)).is_ok() {
                match case {
                    "exit" => {
                        input.write_all(&[1]).unwrap();
                        let _ = issued.recv_timeout(Duration::from_secs(2));
                    }
                    "cancel" | "unconfirmed" => stop.send(()).unwrap(),
                    "disconnected" => drop(stop),
                    "stalled" => {
                        // Hold both channels open until the owner releases them.
                        let _ = issued.recv_timeout(Duration::from_secs(2));
                    }
                    _ => panic!("command after withdrawal"),
                }
            }
            input
        });
        let ttl = Duration::from_millis(if case == "stalled" { 180 } else { 1500 });
        owner.begin(ttl).unwrap();
        let start = Instant::now();
        let result = owner.run_guarded(&mut peer.0, &operator);
        let elapsed = start.elapsed();
        let sent = owner.fixture().on_issue.take().unwrap();
        drop(sent);
        let _input = signal.join().unwrap();
        assert_eq!(result, Err(expected), "{case}");
        let issued = !matches!(case, "precancel" | "preexit" | "duringread");
        assert_eq!(owner.fixture().resets, [u8::from(issued), 0], "{case}");
        assert_eq!(owner.fixture().manual, [None; 2]);
        assert_eq!(lock(&name).unwrap().is_none(), case == "unconfirmed");
        if case == "unconfirmed" {
            assert_eq!(owner.begin(ttl), Err(Fault::Interlock));
        }
        if case == "stalled" {
            assert!(peer.0.try_wait().unwrap().is_none());
            assert!(elapsed < Duration::from_secs(1));
        }
        println!("{case}: {result:?} after {elapsed:?}");
    }
}

#[test]
fn killed_writer_releases_both_channels_before_a_new_lease() {
    let name = namespace("kill");
    let mut peer = Peer::start("worker", &name);
    ready(&peer);
    let mut b = Broker::<2>::default();
    assert!(b.admit(&name, &mut peer, Duration::from_secs(4)));
    assert_eq!(b.tick(&mut peer), Tick::Issued);
    assert_eq!(b.pilot.fixture().manual, [Some(43), None]);
    assert!(Peer::start("busy", &name).0.wait().unwrap().success());

    peer.0.stdin.as_mut().unwrap().write_all(&[1]).unwrap();
    ready(&peer);
    peer.0.kill().unwrap();
    assert!(!peer.0.wait().unwrap().success());
    assert_eq!(b.tick(&mut peer), Tick::Exited);
    assert_eq!(b.pilot.fixture().manual, [None; 2]);
    assert_eq!(b.pilot.fixture().resets, [1, 1]);
    assert!(Peer::start("free", &name).0.wait().unwrap().success());
    let mut replacement = Peer::start("worker", &name);
    ready(&replacement);
    assert!(!b.admit(&name, &mut peer, Duration::from_secs(4)));
    assert!(b.admit(&name, &mut replacement, Duration::from_secs(4)));
    assert_eq!(b.tick(&mut peer), Tick::Rejected);
    assert_eq!(b.pilot.fixture().manual, [None; 2]);
    assert_eq!(b.tick(&mut replacement), Tick::Issued);
    replacement.0.kill().unwrap();
    replacement.0.wait().unwrap();
    assert_eq!(b.tick(&mut replacement), Tick::Exited);
    assert_eq!(b.pilot.fixture().resets, [2, 2]);
    println!("two terminated clients; reset calls 2 per channel; late client rejected");
}

#[test]
fn expiry_fences_a_live_writer_and_failed_restore_retains_lease() {
    for event in [
        "expiry",
        "fault",
        "stale",
        "unverified",
        "cachedauto",
        "newsource",
        "wrongdevice",
        "replaced",
    ] {
        let fault = event == "fault";
        let replaced = event == "replaced";
        let critical = event != "expiry";
        let name = namespace(event);
        let mut peer = Peer::start("worker", &name);
        ready(&peer);
        let mut b = Broker::<2>::default();
        b.pilot.fixture().fail = fault.then_some(0);
        assert!(b.admit(&name, &mut peer, Duration::from_millis(200)));
        assert_eq!(b.tick(&mut peer), Tick::Issued);
        b.pilot.fixture().stale = event == "stale";
        b.pilot.fixture().restore_read = event;
        if event == "newsource" {
            b.pilot.fixture().source += 1;
        }
        let mut ended = Tick::Pending;
        eventually(|| {
            ended = b.tick(&mut peer);
            ended != Tick::Pending
        });
        assert!(peer.0.try_wait().unwrap().is_none());
        assert_eq!(
            ended,
            if critical {
                Tick::RestoreCritical
            } else {
                Tick::Expired
            }
        );
        assert_eq!(b.pilot.fixture().resets, [u8::from(!replaced); 2]);
        let policy = [(fault || replaced).then_some(43), None];
        assert_eq!(b.pilot.fixture().manual, policy);
        assert!(!b.admit(&name, &mut peer, Duration::from_secs(4)));
        assert!(
            Peer::start(if critical { "busy" } else { "free" }, &name)
                .0
                .wait()
                .unwrap()
                .success()
        );

        peer.0.stdin.as_mut().unwrap().write_all(&[1]).unwrap();
        ready(&peer);
        assert_eq!(b.tick(&mut peer), Tick::Rejected);
        assert_eq!(peer.byte().unwrap(), Some(46)); // actual data not dispatched
        assert_eq!(b.pilot.fixture().manual, policy);
        println!(
            "live late frame 46 fenced; recovery {ended:?}, calls {:?}",
            b.pilot.fixture().resets
        );
    }
}

#[test]
fn preflight_refuses_stale_data_and_partial_command_keeps_the_lease() {
    let mut p = Pilot::<_, 2>::new(Fake {
        name: namespace("preflight"),
        stale: true,
        ..Fake::default()
    });
    p.begin(Duration::from_secs(4)).unwrap();
    assert_eq!(p.command(), Err(Fault::Feedback));
    assert_eq!(p.fixture().manual, [None; 2]);
    assert_eq!(p.fixture().resets, [0, 0]);
    assert!(p.fixture().lock.is_none());

    p.fixture().stale = false;
    p.fixture().tach = Some((Instant::now() + Duration::from_secs(10), 1000));
    p.begin(Duration::from_secs(4)).unwrap();
    assert_eq!(p.command(), Err(Fault::Feedback));
    let (old, ..) = <Fake as Backend<2>>::modes(p.fixture());
    let reference = Instant::now();
    p.fixture().tach = Some((reference, 1122));
    p.begin(Duration::from_secs(4)).unwrap();
    assert!(
        !<Fake as Backend<2>>::set_first(
            p.fixture(),
            old,
            43,
            Instant::now() + Duration::from_millis(20)
        ),
        "an old order crossed into a new grant"
    );
    p.command().unwrap(); // issued, not reaction
    assert_eq!(p.check().unwrap(), None);
    sleep(Duration::from_millis(1));
    p.fixture().tach = Some((Instant::now(), 1145));
    assert_eq!(p.check().unwrap(), Some([1145, 1253]));
    assert_eq!(
        p.check().unwrap(),
        None,
        "cached sample cannot confirm twice"
    );
    p.fixture().tach = Some((reference, 1145)); // replay within the freshness budget
    assert_eq!(p.check(), Err(Fault::RestoreCritical));
    assert!(p.fixture().manual == [None; 2] && p.fixture().lock.is_some());

    let mut p = Pilot::<_, 2>::new(Fake {
        name: namespace("between"),
        switch_during_read: true,
        ..Fake::default()
    });
    p.begin(Duration::from_secs(4)).unwrap();
    assert_eq!(p.command(), Err(Fault::RestoreCritical));
    assert_eq!(p.fixture().manual, [None; 2]);
    assert_eq!(p.fixture().resets, [0, 0]); // replacement never touched

    let mut p = Pilot::<_, 2>::new(Fake {
        name: namespace("coupled"),
        ..Fake::default()
    });
    p.fixture().coupled = true;
    p.fixture().fail = Some(0);
    p.begin(Duration::from_secs(4)).unwrap();
    assert_eq!(p.command(), Err(Fault::RestoreCritical));
    assert_eq!(p.fixture().resets, [1, 1]);
    assert_eq!(p.fixture().manual, [Some(43), None]);
    assert!(p.fixture().fenced.is_some() && p.fixture().lock.is_some());
    assert_eq!(p.begin(Duration::from_secs(4)), Err(Fault::Interlock));
}

fn fixture(name: &str) -> Pilot<Fake, 1> {
    let now = Instant::now();
    Pilot::<_, 1>::new(Fake {
        name: namespace(name),
        spin: Some(Spin {
            at: now,
            period: Duration::from_millis(50),
            issued: now,
            spinning: true,
            stall: 40,
            idle_rpm: 0,
            cancel: false,
            requests: vec![],
        }),
        ..Fake::default()
    })
}

#[test]
fn mode_expiring_while_the_sensor_responds_prevents_dispatch() {
    let mut p = fixture("slowread");
    p.begin(Duration::from_secs(4)).unwrap();
    p.fixture().restore_read = "slowread";
    assert_eq!(p.command(), Err(Fault::Expired));
    assert!(p.fixture().spin.as_ref().unwrap().requests.is_empty());
    assert!(p.fixture().lock.is_none());
}

#[test]
fn expired_mode_at_ack_requires_immediate_restoration() {
    let mut p = fixture("oldmode");
    p.begin(Duration::from_secs(4)).unwrap();
    p.fixture().restore_read = "oldmode";
    assert_eq!(p.command(), Err(Fault::Expired));
    assert_eq!(p.fixture().resets, [1, 0]);
    assert!(p.fixture().lock.is_none());
}

#[test]
fn calibration_detects_drift_before_the_next_write() {
    let mut p = fixture("drift");
    p.fixture().restore_read = "drift";
    assert_eq!(p.calibrate().unwrap_err(), Fault::Feedback);
    assert_eq!(p.fixture().spin.as_ref().unwrap().requests.len(), 1);
    assert_eq!(p.fixture().resets, [1, 0]);
    assert!(p.fixture().lock.is_none());
}

#[test]
fn hardware_output_must_follow_the_requested_duty() {
    for mismatch in ["wrongtarget", "wrongoutput"] {
        let mut p = fixture(mismatch);
        p.begin(Duration::from_secs(4)).unwrap();
        p.fixture().restore_read = mismatch;
        assert_eq!(p.command(), Err(Fault::Feedback));
        assert_eq!(p.fixture().resets, [1, 0]);
        assert!(p.fixture().lock.is_none());
    }
}

fn failed_recovery(failure: &'static str) -> Pilot<Fake, 1> {
    let mut p = fixture(failure);
    p.begin(Duration::from_secs(4)).unwrap();
    let at = p.fixture().spin.as_ref().unwrap().at;
    p.fixture().tach = Some((at, 1200));
    p.command().unwrap();
    p.fixture().tach = None;
    p.fixture().restore_read = failure;
    assert_eq!(p.stop(), Err(Fault::RestoreCritical), "{failure}");
    assert_eq!(p.fixture().resets, [1, 0]);
    assert!(p.fixture().lock.is_some());
    p
}

#[test]
fn spinning_rotor_alone_cannot_prove_autonomous_recovery() {
    for failure in [
        "fixed47",
        "unpowered",
        "low",
        "cachedoutput",
        "futureoutput",
        "invalidoutput",
    ] {
        let mut p = failed_recovery(failure);
        assert_eq!(p.begin(Duration::from_secs(4)), Err(Fault::Interlock));
    }
}

#[test]
fn recovery_includes_fencing_and_reset_latency() {
    for delay in ["slowreset", "slowfence"] {
        let mut p = failed_recovery(delay);
        assert_eq!(p.stop(), Err(Fault::RestoreCritical));
        assert_eq!(p.fixture().resets, [1, 0]);
    }
}

#[test]
fn calibration_measures_hysteresis_and_releases_only_after_verified_auto() {
    let mut p = fixture("case");
    let ttl = Duration::from_secs(4);
    p.fixture().coupled = true;
    assert_eq!(p.begin(ttl), Err(Fault::Interlock));
    assert!(p.fixture().lock.is_none());
    p.fixture().coupled = false;
    p.begin(ttl).unwrap();
    let at = p.fixture().spin.as_ref().unwrap().at;
    p.fixture().tach = Some((at, 1200));
    p.command().unwrap();
    assert_eq!(p.fixture().manual, [Some(43), None]);
    p.fixture().tach = Some((at, 1290)); // changed value, same sample identity
    assert_eq!(p.check(), Err(Fault::RestoreCritical));
    assert!(p.fixture().lock.is_some() && p.fixture().resets == [1, 0]);

    let mut p = fixture("lateack");
    p.begin(ttl).unwrap();
    p.fixture().restore_read = "lateack";
    assert_eq!(p.command(), Err(Fault::Expired));
    assert!(p.fixture().manual == [None; 2] && p.fixture().lock.is_none());

    let mut p = fixture("sweep");
    let r = p.calibrate().unwrap();
    assert_eq!(r.stall, Some([30, 40]));
    assert_eq!(r.start, Some([40, 50]));
    assert!(r.rows.contains(&(50, 1500, false)) && r.rows.contains(&(40, 1200, true)));
    let usable =
        calibration_curve::Calibration::from_rows(r.rows.iter().copied().map(Some)).unwrap();
    #[cfg(feature = "cooling-lab")]
    {
        use std::fs::{File, OpenOptions};
        let target = "fixture/front-0";
        let bytes = sim_profile::encode(target, r).unwrap();
        let path = std::env::temp_dir().join(format!("prisme-mock-{}.json", std::process::id()));
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
            .unwrap();
        let written = file.write_all(&bytes).and_then(|_| file.sync_all());
        drop(file);
        let reopened = File::open(&path)
            .ok()
            .and_then(|file| sim_profile::reopen(file, target));
        std::fs::remove_file(&path).unwrap();
        written.unwrap();
        let reopened = reopened.unwrap();
        assert_eq!((reopened.rpm(45), reopened.duty(1650)), (None, Some(55)));
        assert!(sim_profile::reopen(bytes.as_slice(), "fixture/back-1").is_none());

        let mut draft: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        draft["rows"][0][2] = false.into(); // An avoided region must stay avoided.
        let altered = serde_json::to_vec(&draft).unwrap();
        assert!(sim_profile::reopen(altered.as_slice(), target).is_none());
        let mut too_large = bytes;
        too_large.resize(2049, b' '); // Valid JSON prefix is not enough.
        assert!(sim_profile::reopen(too_large.as_slice(), target).is_none());
    }
    assert_eq!(usable.rpm(45), None);
    assert_eq!(usable.rpm(55), Some(1650));
    assert_eq!(usable.duty(1650), Some(55));
    assert_eq!(
        calibration_curve::Calibration::linear([500, 2500])
            .unwrap()
            .rpm(50),
        Some(1500)
    );
    assert_eq!(p.fixture().resets, [1, 0]);
    assert!(p.fixture().lock.is_none());
    let plan = &p.fixture().spin.as_ref().unwrap().requests;
    assert_eq!(
        plan.iter().map(|x| x.0).collect::<Vec<_>>(),
        [70, 60, 50, 40, 30, 40, 50]
    );
    assert!(
        plan.windows(2)
            .all(|w| w[1].1.duration_since(w[0].1) >= Duration::from_millis(250))
    );

    let mut p = fixture("unstalled");
    p.fixture().spin.as_mut().unwrap().stall = 20;
    let r = p.calibrate().unwrap();
    assert_eq!((r.start, r.stall), (None, None));
    assert!(r.rows.iter().all(|row| row.2));
    #[cfg(feature = "cooling-lab")]
    assert!(sim_profile::encode("fixture/front-0", r).is_none());

    let mut p = fixture("settleboundary");
    p.fixture().spin.as_mut().unwrap().period = Duration::from_millis(40);
    p.calibrate().unwrap();
    let requests = &p.fixture().spin.as_ref().unwrap().requests;
    // 120 ms is exactly on the settle edge. It cannot enter the 3-sample window.
    assert_eq!(
        requests[1].1.duration_since(requests[0].1),
        Duration::from_millis(240)
    );

    for (event, expected) in [
        ("missing", Fault::Feedback),
        ("replay", Fault::RestoreCritical),
        ("unmapped", Fault::Interlock),
        ("deadband", Fault::Feedback),
        ("coupledcase", Fault::Interlock),
    ] {
        let mut p = fixture(event);
        let f = p.fixture();
        match event {
            "missing" => f.restore_read = "missing",
            "replay" => f.tach = Some((f.spin.as_ref().unwrap().at, 1122)),
            "unmapped" => f.spin = None,
            "deadband" => f.spin.as_mut().unwrap().idle_rpm = 90,
            "coupledcase" => f.coupled = true,
            _ => unreachable!(),
        }
        let interlock = expected == Fault::Interlock;
        assert_eq!(p.calibrate().unwrap_err(), expected, "{event}");
        assert_eq!(p.fixture().resets, [u8::from(!interlock), 0]);
        if interlock {
            assert_eq!(p.fixture().manual, [None; 2]);
        }
        assert_eq!(p.fixture().lock.is_some(), event == "replay");
    }

    for (name, expected) in [
        ("cancel", Fault::Cancelled),
        ("cancelcrit", Fault::RestoreCritical),
    ] {
        let failed_restore = expected == Fault::RestoreCritical;
        let mut p = fixture(name);
        p.fixture().spin.as_mut().unwrap().cancel = true;
        p.fixture().fail = failed_restore.then_some(0);
        assert_eq!(p.calibrate().unwrap_err(), expected);
        assert_eq!(p.fixture().lock.is_some(), failed_restore);
    }
}
