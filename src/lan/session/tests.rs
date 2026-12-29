use super::*;
use std::{
    net::UdpSocket,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
};

struct Sink(UdpSocket);
impl Output for Sink {
    fn check(&self) -> Status {
        Ok(())
    }
    fn send(&self, packet: &[u8]) -> Status {
        self.0.send(packet).map(|_| ()).map_err(|_| FAILED)
    }
}
fn pair() -> (Sink, UdpSocket) {
    let receiver = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    receiver
        .set_read_timeout(Some(Duration::from_secs(2)))
        .unwrap();
    let sender = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    sender.connect(receiver.local_addr().unwrap()).unwrap();
    (Sink(sender), receiver)
}
fn mock(last: u8) -> Target {
    Target::parse(
        &format!("10.2.3.{last}"),
        Protocol::Wled,
        "2",
        Mapping::Center,
        false,
    )
    .unwrap()
}
fn receive(receiver: &UdpSocket) -> Vec<u8> {
    let mut packet = [0u8; 1500];
    let n = receiver.recv(&mut packet).unwrap();
    packet[..n].to_vec()
}
fn silent(receiver: &UdpSocket) {
    receiver.set_nonblocking(true).unwrap();
    assert_eq!(
        receiver.recv(&mut [0; 1500]).unwrap_err().kind(),
        std::io::ErrorKind::WouldBlock
    );
}
fn wait_for_exit(s: &mut Session, i: usize) {
    let begin = Instant::now();
    while s.slots[i].active() {
        s.tick(&[], 100, None, false);
        assert!(begin.elapsed() < Duration::from_secs(3));
        thread::sleep(Duration::from_millis(5));
    }
}
const LIMIT: Duration = Duration::from_secs(5);

#[test]
fn lab_and_tests_never_open_an_external_output() {
    let mut s = Session::default();
    assert!(!s.active());
    assert_eq!(
        s.start(0, mock(4), 0),
        Err("Banc d’essai en lecture seule.")
    );
    assert!(!s.active());
}

#[test]
fn parallel_outputs_deliver_distinct_datagrams_and_stop_independently() {
    let mut s = Session::default();
    let (a, ar) = pair();
    let (b, br) = pair();
    let mut ddp = mock(5);
    ddp.protocol = Protocol::Ddp;
    s.launch(0, mock(4), move || Ok(a), || true, LIMIT).unwrap();
    s.launch(2, ddp, move || Ok(b), || true, LIMIT).unwrap();
    assert_eq!(s.count(), 2);
    let image = vec![[12, 30, 80]; PIXELS];
    s.tick(&image, 50, Some(Instant::now()), false);
    assert_eq!(receive(&ar), [2, 2, 6, 15, 40, 6, 15, 40]);
    assert_eq!(
        receive(&br),
        [0x41, 0, 11, 1, 0, 0, 0, 0, 0, 6, 6, 15, 40, 6, 15, 40]
    );
    s.slots[0].stop();
    assert_eq!(s.count(), 1);
    thread::sleep(Duration::from_millis(110));
    s.tick(&image, 100, Some(Instant::now()), false);
    assert_eq!(&receive(&br)[10..], &[12, 30, 80, 12, 30, 80]);
    assert!(s.slots[2].sent());
    s.tick(&image, 100, Some(Instant::now()), true);
    assert!(!s.active());
    silent(&ar);
    silent(&br);
}

#[test]
fn no_replacement_no_duplicate_ip_and_no_out_of_bounds_slot() {
    let mut s = Session::default();
    let (a, _) = pair();
    s.launch(0, mock(4), move || Ok(a), || true, LIMIT).unwrap();
    let mut other = mock(4);
    other.protocol = Protocol::Ddp;
    for (i, t) in [(1, other), (0, mock(5)), (4, mock(8))] {
        assert!(
            s.launch::<Sink>(i, t, || panic!("must not open"), || true, LIMIT)
                .is_err()
        );
    }
    assert_eq!(s.count(), 1);
    s.stop();
    assert!(!s.active());
}

#[test]
fn an_unavailable_controller_does_not_stop_healthy_peers() {
    let mut s = Session::default();
    let (a, ar) = pair();
    s.launch(0, mock(4), move || Ok(a), || true, LIMIT).unwrap();
    s.launch::<Sink>(1, mock(5), || Err(UNAVAILABLE), || true, LIMIT)
        .unwrap();
    wait_for_exit(&mut s, 1);
    assert_eq!(s.slots[1].issue, Some(UNAVAILABLE));
    assert_eq!(s.count(), 1);
    s.tick(&vec![[255; 3]; PIXELS], 100, Some(Instant::now()), false);
    assert_eq!(receive(&ar), [2, 2, 255, 255, 255, 255, 255, 255]);
    s.stop();
}

#[test]
fn suspended_or_expired_workers_cannot_resume_or_emit_an_old_preview() {
    for suspended in [true, false] {
        let mut s = Session::default();
        let (a, ar) = pair();
        let before = Instant::now() - Duration::from_secs(4);
        let allow = Arc::new(AtomicBool::new(true));
        let permit = allow.clone();
        s.launch(
            0,
            mock(4),
            move || Ok(a),
            move || permit.load(Ordering::Acquire),
            Duration::from_millis(100),
        )
        .unwrap();
        allow.store(!suspended, Ordering::Release);
        let image = vec![[123; 3]; PIXELS];
        s.tick(
            &image,
            100,
            Some(if suspended { Instant::now() } else { before }),
            false,
        );
        wait_for_exit(&mut s, 0);
        assert_eq!(s.slots[0].issue, Some(EXPIRED));
        allow.store(true, Ordering::Release);
        s.tick(&image, 100, Some(Instant::now()), false);
        assert!(!s.active());
        silent(&ar);
    }
}

#[test]
fn only_new_current_samples_survive_the_worker_queue() {
    let mut s = Session::default();
    let (a, ar) = pair();
    s.launch(
        0,
        mock(4),
        move || Ok(a),
        || true,
        Duration::from_millis(700),
    )
    .unwrap();
    let image = vec![[1, 2, 3]; PIXELS];
    let now = Instant::now();
    s.tick(&image, 100, Some(now), false);
    assert_eq!(receive(&ar), [2, 2, 1, 2, 3, 1, 2, 3]);
    thread::sleep(Duration::from_millis(100));
    s.tick(&image, 100, Some(now), false);
    s.tick(&image, 100, Some(now + Duration::from_secs(15)), false);
    wait_for_exit(&mut s, 0);
    silent(&ar);
}

#[test]
fn permission_or_silence_expiring_during_route_lookup_blocks_the_pending_packet() {
    interrupted(Protocol::Wled, false);
    interrupted(Protocol::Ddp, true);
}

fn interrupted(protocol: Protocol, expire: bool) {
    let lifetime = if expire {
        Duration::from_millis(80)
    } else {
        LIMIT
    };
    struct Revoked {
        expire: bool,
        sink: Sink,
        permit: Arc<AtomicBool>,
    }
    impl Output for Revoked {
        fn check(&self) -> Status {
            if self.expire {
                thread::sleep(Duration::from_millis(100));
            } else {
                self.permit.store(false, Ordering::Release);
            }
            Ok(())
        }
        fn send(&self, packet: &[u8]) -> Status {
            self.sink.send(packet)
        }
    }
    let mut s = Session::default();
    let (a, ar) = pair();
    let permit = Arc::new(AtomicBool::new(true));
    let monitor = permit.clone();
    let mut target = mock(4);
    target.protocol = protocol;
    let output = Revoked {
        sink: a,
        permit,
        expire,
    };
    s.launch(
        0,
        target,
        move || Ok(output),
        move || monitor.load(Ordering::Acquire),
        lifetime,
    )
    .unwrap();
    s.tick(&vec![[255; 3]; PIXELS], 100, Some(Instant::now()), false);
    wait_for_exit(&mut s, 0);
    assert_eq!(s.slots[0].issue, Some(EXPIRED));
    silent(&ar);
}

#[test]
fn dropping_a_session_joins_workers_even_without_a_first_picture() {
    let mut s = Session::default();
    let (a, ar) = pair();
    let permit = Arc::new(AtomicBool::new(true));
    let worker = Arc::downgrade(&permit);
    s.launch(
        0,
        mock(4),
        move || Ok(a),
        move || permit.load(Ordering::Acquire),
        LIMIT,
    )
    .unwrap();
    drop(s);
    assert!(worker.upgrade().is_none());
    silent(&ar);
}
