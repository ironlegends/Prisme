use super::*;

#[test]
fn wled_releases_control_after_two_seconds_and_sends_rgb_in_order() {
    let pixels = [[17, 11, 6], [8, 7, 55]];
    assert_eq!(
        Protocol::Wled.packet(&pixels).as_deref(),
        Some([2, 2, 17, 11, 6, 8, 7, 55].as_slice())
    );
}

#[test]
fn wled_never_splits_or_truncates_a_strip() {
    assert!(Protocol::Wled.packet(&[]).is_none());
    assert_eq!(Protocol::Wled.packet(&[[3; 3]; 490]).unwrap().len(), 1472);
    assert!(Protocol::Wled.packet(&[[3; 3]; 491]).is_none());
}
#[test]
fn ddp_pushes_one_complete_rgb24_frame_at_offset_zero() {
    let pixels = [[17, 11, 6], [8, 7, 55]];
    assert_eq!(
        Protocol::Ddp.packet(&pixels).as_deref(),
        Some([0x41, 0, 0x0b, 1, 0, 0, 0, 0, 0, 6, 17, 11, 6, 8, 7, 55].as_slice())
    );
}

#[test]
fn ddp_encodes_byte_length_in_network_order_and_limits_payload_to_1440() {
    assert!(Protocol::Ddp.packet(&[]).is_none());
    let frame = Protocol::Ddp.packet(&[[3; 3]; 480]).unwrap();
    assert_eq!(frame.len(), 1450);
    assert_eq!(&frame[8..10], &[0x05, 0xa0]);
    assert!(Protocol::Ddp.packet(&[[3; 3]; 481]).is_none());
}

#[test]
fn targets_are_numeric_private_ipv4_only_with_fixed_ports() {
    let parse = |ip| Target::parse(ip, Protocol::Wled, "78", Mapping::Center, false);
    for ip in ["10.1.2.3", "172.16.0.1", "172.31.254.1"] {
        assert_eq!(parse(ip).unwrap().protocol.port(), 21324);
    }
    assert_eq!(Protocol::Ddp.port(), 4048);
    for ip in [
        "0.0.0.0",
        "1.2.3.4",
        "100.64.0.8",
        "127.0.0.1",
        "169.254.1.2",
        "172.15.1.2",
        "172.32.1.2",
        "192.0.2.5",
        "224.0.0.1",
        "255.255.255.255",
        "10.9.1.5:53",
        "::1",
        "::ffff:10.8.0.3",
        "10.9.0.2/24",
        "10.9.01.9",
        "10.7",
        "lamp.local",
        "http://10.1.1.1",
        "",
    ] {
        assert!(parse(ip).is_err(), "{ip}");
    }
}

#[test]
fn controller_lengths_are_checked_before_consent() {
    let parse = |protocol, n| Target::parse("10.1.2.3", protocol, n, Mapping::Solid, true);
    for protocol in [Protocol::Wled, Protocol::Ddp] {
        for count in [
            "0",
            "-2",
            "+4",
            "255.0",
            "0x40",
            "99999999999999999999999",
            "491",
            "",
        ] {
            assert!(parse(protocol, count).is_err());
        }
        assert_eq!(parse(protocol, "1").unwrap().leds, 1);
    }
    assert_eq!(parse(Protocol::Wled, "490").unwrap().leds, 490);
    assert_eq!(parse(Protocol::Ddp, "480").unwrap().leds, 480);
    assert!(parse(Protocol::Ddp, "481").is_err());
}

fn target() -> Target {
    Target {
        address: Ipv4Addr::new(10, 1, 2, 3),
        protocol: Protocol::Wled,
        leds: 2,
        mapping: Mapping::Center,
        reverse: false,
    }
}

#[test]
fn sampling_uses_the_composed_canvas_brightness_and_direction() {
    use crate::engine::{PIXELS, WIDTH};
    let mut image = vec![[255, 0, 0]; PIXELS];
    for row in image.chunks_mut(WIDTH) {
        row[WIDTH / 2..].fill([0, 30, 90]);
    }
    let mut t = target();
    assert!(t.pixels(&image[1..], 100).is_none());
    assert!(t.pixels(&image, 101).is_none());
    assert_eq!(t.pixels(&image, 50).unwrap(), [[128, 0, 0], [0, 15, 45]]);
    t.reverse = true;
    assert_eq!(t.pixels(&image, 100).unwrap(), [[0, 30, 90], [255, 0, 0]]);
    t.mapping = Mapping::Solid;
    assert_eq!(t.pixels(&image, 100).unwrap(), [[128, 15, 45]; 2]);
    t.mapping = Mapping::Perimeter;
    t.reverse = false;
    t.leds = 4;
    assert_eq!(
        t.pixels(&image, 100).unwrap(),
        [[255, 0, 0], [0, 30, 90], [0, 30, 90], [255, 0, 0]]
    );
    assert_eq!(t.pixels(&image, 0).unwrap(), [[0, 0, 0]; 4]);
}
