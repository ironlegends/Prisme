use super::*;
use crate::lan::Mapping;

fn direct_strip(n: usize, kind: u32, mode: &str, address: &str) -> Vec<u8> {
    let mut body = fixture("Test strip", address, &vec!["LED"; n], mode);
    body[4..8].copy_from_slice(&kind.to_le_bytes());
    body
}

#[test]
fn queued_mode_change_stops_direct_before_the_next_color() {
    let (mut server, peer) = mock_sdk(|s| {
        request(s, 0, 0, &[], Some(&[1, 0, 0, 0, 8, 0, 0, 0]), 0);
        describe(s, 8, direct_strip(1, 4, "Direct", "USB"));
        signal(s, 8, 1, &direct_strip(1, 4, "Rainbow", "USB")[4..]);
        assert_eq!(s.read(&mut [0]).unwrap(), 0, "Output after change");
    });
    server.direct[0].mapping = Some(direct::Map::Strip(Mapping::Center, false));
    assert_eq!(server.socket.peek(&mut [0]).unwrap(), 1);
    let result = server.send_direct(&[(8, vec![[1, 2, 3]])], || false);
    drop(server);
    peer.join().unwrap();
    assert!(result.unwrap_err().contains("inventaire"));
}

#[test]
fn direct_refuses_auto_save_and_nonlocal_or_hidden_controllers() {
    let strip = direct_strip(8, 4, "Direct", "local");
    let flags = strip.windows(7).position(|m| m == b"Direct\0").unwrap() + 7;
    let tail = strip.len() - 12;
    for (pos, mask) in [(flags, 0x220u32), (tail, 2), (tail, 4), (tail, 9)] {
        let mut bytes = strip.clone();
        bytes[pos..pos + 4].copy_from_slice(&mask.to_le_bytes());
        assert!(direct::candidate(1, &bytes).unwrap().is_none());
    }
    let mut rival = fixture("SteelSeries Rival 5", "HID: Test", &["LED"], "Direct");
    rival[4] = 6;
    assert!(direct::candidate(1, &rival).unwrap().is_none());
}

#[test]
fn direct_candidates_are_opt_in_and_exclude_unknown_coolers_and_incompatible_modes() {
    for kind in [3, 0, 1, 2, 11, 13, 14, 21, 99] {
        assert!(
            direct::candidate(31, &direct_strip(1, kind, "Direct", "local"))
                .unwrap()
                .is_none()
        );
    }
    let mut inactive = direct_strip(8, 4, "Direct", "local");
    let name = inactive.windows(7).position(|v| v == b"Direct\0").unwrap();
    inactive[name - 6..name - 2].copy_from_slice(&1u32.to_le_bytes());
    assert!(direct::candidate(1, &inactive).unwrap().is_none());
    for body in [
        direct_strip(0, 4, "Direct", "local"),
        direct_strip(513, 5, "Direct", "local"),
        direct_strip(20, 6, "Rainbow", "local"),
    ] {
        assert!(direct::candidate(31, &body).unwrap().is_none());
    }
    let body = direct_strip(512, 4, "Direct", "USB");
    let peer = direct::candidate(3, &body).unwrap().unwrap();
    let mut info = Inventory {
        direct: vec![peer],
        other_count: 1,
        ..Default::default()
    };
    assert!(info.validate(0, |_| true).is_err());
    info.direct[0].mapping = Some(direct::Map::Strip(Mapping::Center, false));
    assert!(info.validate(31, |_| true).is_err());
    info.validate(0, |_| false).unwrap();
    assert_eq!(info.active_points(), 512);
    assert_eq!(info.active_targets(), 1);
    for i in 0..body.len() {
        assert!(direct::candidate(3, &body[..i]).is_err(), "{i}");
    }
}

#[test]
fn opaque_metadata_in_a_third_party_strip_does_not_block_the_other_controllers() {
    let mut data = direct_strip(8, 4, "Direct", "USB");
    for label in [&b"vendor"[..], b"serial", b"LED"] {
        let at = data.windows(label.len()).position(|s| s == label).unwrap();
        data[at] = 0xFF;
    }
    let peer = direct::candidate(71, &data).unwrap().unwrap();
    assert_eq!(peer.mapping, None);
    assert_eq!(peer.leds, 8);
}
#[test]
fn changing_the_direct_peripheral_under_a_reused_id_requires_manual_selection_again() {
    let make = |addr: &str| Inventory {
        direct: vec![
            direct::candidate(42, &direct_strip(10, 5, "Direct", addr))
                .unwrap()
                .unwrap(),
        ],
        other_count: 1,
        ..Default::default()
    };
    let mut selected = make("USB port 1");
    selected.direct[0].mapping = Some(direct::Map::Strip(Mapping::Center, true));
    let mut fresh = make("USB port 1");
    fresh.confirm(Some(&selected)).unwrap();
    assert_eq!(fresh.active_targets(), 1);
    let mut replaced = make("USB port 2");
    assert!(replaced.confirm(Some(&selected)).is_err());
    assert_eq!(replaced.active_targets(), 0);
    let mut bytes = direct_strip(10, 5, "Direct", "USB port 1");
    let flags = bytes.len() - 12;
    bytes[flags - 3] = 61; // Une couleur peut changer entre deux lectures.
    let mut read = make("USB port 1");
    read.direct[0] = direct::candidate(42, &bytes).unwrap().unwrap();
    read.confirm(Some(&selected)).unwrap();
    bytes[flags] = 1; // Le statut du contrôleur, lui, fait partie de l’identité.
    read.direct[0] = direct::candidate(42, &bytes).unwrap().unwrap();
    assert!(read.confirm(Some(&selected)).is_err());
    assert!(!format!("{selected:?}").contains("USB port"));
}
#[test]
fn one_explicit_sdk_selection_sends_only_colors_after_two_matching_inventories() {
    let (release, hold) = std::sync::mpsc::channel();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let peer = thread::spawn(move || {
        let list = [2u32, 8, 9].map(u32::to_le_bytes).concat();
        for pass in 0..2 {
            let mut s = sdk_peer(&listener);
            request(&mut s, 0, 0, &[], Some(&list), 0);
            for id in [8, 9] {
                let strip = direct_strip(200, 4, "Direct", &format!("USB {id}"));
                describe(&mut s, id, strip);
            }
            if pass == 1 {
                let mut packet = 806u32.to_le_bytes().to_vec();
                packet.extend(200u16.to_le_bytes());
                for _ in 0..200 {
                    packet.extend([40, 20, 80, 0]);
                }
                // The engine must continue even when a device is slow to acknowledge.
                hold.recv_timeout(Duration::from_secs(2)).unwrap();
                request(&mut s, 9, 1050, &packet, None, 0);
            }
            assert_eq!(s.read(&mut [0]).unwrap(), 0, "Extra action sent");
        }
    });
    let connect = || Server::from_socket(TcpStream::connect(addr).unwrap()).unwrap();
    let mut checked = connect().inventory();
    assert_eq!(checked.direct.len(), 2);
    checked.direct[1].mapping = Some(direct::Map::Strip(Mapping::Center, true));
    let mut server = connect();
    server.confirm(Some(&checked), 0, |_| false).unwrap();
    let mut pic = crate::engine::Picture::new(0, 0);
    pic.update(&vec![[80, 40, 160]; crate::engine::PIXELS]);
    let mut output = stream::Output::new(server).unwrap();
    let frame = crate::engine::Frame::new();
    let epoch = crate::desktop::output_epoch();
    assert!(
        output
            .tick(&frame, true, &pic, 50, epoch.wrapping_add(1))
            .is_err()
    );
    assert!(
        output
            .tick(&frame, true, &pic, 50, epoch)
            .unwrap()
            .is_none()
    );
    for _ in 0..10 {
        assert!(
            output
                .tick(&frame, true, &pic, 50, epoch)
                .unwrap()
                .is_none()
        );
    }
    release.send(()).unwrap();
    let start = Instant::now();
    loop {
        if let Some(stats) = output.tick(&frame, false, &pic, 50, epoch).unwrap() {
            assert_eq!(stats.direct_frames, 1);
            assert_eq!(stats.replaced, 9);
            break;
        }
        assert!(start.elapsed() < Duration::from_secs(2));
        thread::yield_now();
    }
    output.finish().unwrap();
    peer.join().unwrap();
}
