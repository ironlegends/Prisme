//! Tests de la lampe Govee avec une lampe simulée sur la boucle locale.
use super::*;
#[test]
fn uniform_fallback_averages_only_the_ten_areas() {
    let mut pixels = [[251, 10, 0]; 10];
    pixels[..5].fill([0, 110, 50]);
    assert_eq!(
        crate::engine::average(pixels.iter()).unwrap(),
        [126, 60, 25]
    );
    let response = json!({"color":{"r":25,"g":30,"b":5},"colorTemInKelvin":4200,"extra":9});
    assert_eq!(
        Original::parse(&response).unwrap().data(),
        json!({"color":{"r":25,"g":30,"b":5},"colorTemInKelvin":4200})
    );
    assert!(
        Original::parse(&json!({"color":{"r":999,"g":30,"b":5},"colorTemInKelvin":0})).is_none()
    );
}
pub(crate) fn binding() -> Binding {
    Binding {
        layout: ZoneMap::Auto,
        device: Device {
            sku: "H61D3",
            addr: Ipv4Addr::new(10, 0, 0, 3),
            id: fingerprint("DEMO").unwrap(),
        },
        link: route::fixture(),
    }
}
fn fixture() -> Result<(Light, UdpSocket), String> {
    let loopback = Ipv4Addr::LOCALHOST;
    let peer = UdpSocket::bind((loopback, 0)).map_err(io)?;
    peer.set_read_timeout(Some(Duration::from_secs(2)))
        .map_err(io)?;
    let port = peer.local_addr().map_err(io)?.port();
    let client = UdpSocket::bind((loopback, 0)).map_err(io)?;
    let light = Light {
        layout: ZoneMap::Auto,
        initial_level: None,
        socket: client,
        device: Device {
            sku: "H61D3",
            addr: loopback,
            id: fingerprint("DEMO").unwrap(),
        },
        link: None,
        segments: 10,
        recovering: false,
        fault: None,
        on: false,
        checks: 0,
        level: 50,
        activated: None,
        last_frame: None,
        woke: false,
        checked: Instant::now(),
        pending: None,
        ports: [port, port],
        original: None,
        mode: LampMode::Off,
    };
    Ok((light, peer))
}
fn reply_status(peer: &UdpSocket, source: SocketAddr, power: u8) {
    let reply = json!({"msg":{"cmd":"devStatus","data":{"onOff":power,"brightness":50}}});
    peer.send_to(reply.to_string().as_bytes(), source).unwrap();
}
#[test]
fn power_confirmation_waits_for_a_delayed_lamp_without_repeating_turn() -> Result<(), String> {
    let (mut light, peer) = fixture()?;
    let mock = std::thread::spawn(move || {
        let mut raw = [0; 1024];
        let mut commands = Vec::new();
        let mut states = [0, 1, 1, 0].into_iter();
        while let Ok((n, source)) = peer.recv_from(&mut raw) {
            let v: Value = serde_json::from_slice(&raw[..n]).unwrap();
            let kind = v["msg"]["cmd"].as_str().unwrap();
            commands.push(kind.to_owned());
            if kind == "devStatus" {
                reply_status(&peer, source, states.next().unwrap());
                if states.len() == 0 {
                    break;
                }
            }
        }
        commands
    });
    let start = light.start(true, LampMode::Zones, || Ok(()));
    let end = light.stop();
    let sent = mock.join().unwrap();
    start?;
    end?;
    assert_eq!(
        sent,
        [
            "turn",
            "devStatus",
            "devStatus",
            "razer",
            "razer",
            "turn",
            "devStatus",
            "devStatus"
        ]
    );
    assert!(!light.woke && light.fault.is_none());
    Ok(())
}
fn reply_to_cancelled_wake(peer: UdpSocket, final_power: u8) {
    let mut buf = [0; 1024];
    for power in [1, 0] {
        let (n, _) = peer.recv_from(&mut buf).unwrap();
        let packet: Value = serde_json::from_slice(&buf[..n]).unwrap();
        assert_eq!(packet["msg"], json!({"cmd":"turn","data":{"value":power}}));
    }
    let (n, source) = peer.recv_from(&mut buf).unwrap();
    let packet: Value = serde_json::from_slice(&buf[..n]).unwrap();
    assert_eq!(packet["msg"]["cmd"], "devStatus");
    reply_status(&peer, source, final_power);
}
fn cancel_start(light: &mut Light, reason: &str) -> Result<(), String> {
    let mut calls = 0;
    light.start(true, LampMode::Zones, || {
        calls += 1;
        if calls > 1 {
            Err(reason.into())
        } else {
            Ok(())
        }
    })
}
#[test]
fn cancel_after_wake_reverts_without_starting_effect() -> Result<(), String> {
    let (mut light, peer) = fixture()?;
    let mock = std::thread::spawn(move || reply_to_cancelled_wake(peer, 0));
    let err = cancel_start(&mut light, "Annulation").unwrap_err();
    assert_eq!(err, "Annulation");
    assert!(light.activated.is_none() && !light.woke);
    mock.join().unwrap();
    Ok(())
}
#[test]
fn cancelled_start_off_failure_stays_visible_through_close() -> Result<(), String> {
    let (mut light, peer) = fixture()?;
    let mock = std::thread::spawn(move || reply_to_cancelled_wake(peer, 1));
    let result = cancel_start(&mut light, "Annulé");
    assert!(result.unwrap_err().contains("Restauration Govee"));
    let mut state = crate::runtime::View::default();
    state.remember(&light);
    drop(light);
    assert!(state.blocks(&crate::runtime::Command::Preview));
    assert!(state.finish().unwrap_err().contains("encore allumée"));
    mock.join().unwrap();
    Ok(())
}
#[test]
fn discovery_honors_cancellation_without_sending_or_waiting() -> Result<(), String> {
    let s = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).map_err(io)?;
    let no = || true;
    let deadline = Instant::now() + Duration::from_secs(1);
    assert!(
        receive(&s, deadline, &no, |_, _| true)
            .unwrap_err()
            .contains("annulée")
    );
    assert!(scan(&s, binding(), &no).unwrap_err().contains("annulée"));
    Ok(())
}
fn activated(mode: LampMode) -> Result<(Light, UdpSocket), String> {
    let (mut light, peer) = fixture()?;
    light.socket.set_nonblocking(true).map_err(io)?;
    light.mode = mode;
    light.activated = Some(Instant::now());
    Ok((light, peer))
}
fn queued_off(mode: LampMode, woke: bool, packet: &[u8]) -> Result<(Light, UdpSocket), String> {
    let (mut light, peer) = activated(mode)?;
    light.on = true;
    light.woke = woke;
    light.pending = Some(Probe {
        kind: Question::Status,
        attempt: 1,
        deadline: Instant::now() + Duration::from_secs(1),
    });
    peer.send_to(packet, light.socket.local_addr().map_err(io)?)
        .map_err(io)?;
    Ok((light, peer))
}
pub(crate) fn manual_off() -> Result<(Light, UdpSocket), String> {
    let (light, peer) = queued_off(
        LampMode::Zones,
        false,
        br#"{"msg":{"cmd":"devStatus","data":{"onOff":0}}}"#,
    )?;
    peer.set_nonblocking(true).map_err(io)?;
    Ok((light, peer))
}
fn expect_silence(peer: &UdpSocket) -> Result<(), String> {
    peer.set_nonblocking(true).map_err(io)?;
    assert_eq!(
        peer.recv_from(&mut [0; 512]).unwrap_err().kind(),
        std::io::ErrorKind::WouldBlock
    );
    Ok(())
}
#[test]
fn power_off_queued_immediately_before_stop_does_not_restore_old_colors() -> Result<(), String> {
    let (mut light, peer) = manual_off()?;
    light.stop()?;
    assert!(!light.on && !light.woke && light.activated.is_none());
    assert_eq!(
        peer.recv_from(&mut [0; 256]).unwrap_err().kind(),
        std::io::ErrorKind::WouldBlock
    );
    Ok(())
}
#[test]
fn user_power_off_disarms_without_replaying_an_effect_or_waking() -> Result<(), String> {
    for mode in [LampMode::Zones, LampMode::Solid] {
        let (mut light, peer) = queued_off(
            mode,
            true,
            br#"{"msg":{"cmd":"devStatus","data":{"brightness":42,"onOff":0}}}"#,
        )?;
        assert!(
            light
                .frame(&[[90, 1, 3]; 10])
                .unwrap_err()
                .contains("éteinte")
        );
        assert!(!light.on && !light.woke && light.activated.is_none());
        light.stop()?;
        drop(light);
        expect_silence(&peer)?;
    }
    Ok(())
}
#[test]
fn three_lost_replies_pause_the_lamp_then_confirm_before_resume() -> Result<(), String> {
    let (mut light, peer) = activated(LampMode::Zones)?;
    light.pending = Some(Probe {
        kind: Question::Status,
        attempt: 3,
        deadline: Instant::now(),
    });
    assert!(!light.frame(&[[17, 23, 0]; 10])?);
    assert!(light.recovering);
    let mut buf = [0; 512];
    let (n, src) = peer.recv_from(&mut buf).map_err(io)?;
    let msg: Value = serde_json::from_slice(&buf[..n]).unwrap();
    assert_eq!(msg["msg"]["cmd"], "devStatus");
    peer.send_to(
        br#"{"msg":{"cmd":"devStatus","data":{"brightness":50,"onOff":1}}}"#,
        src,
    )
    .map_err(io)?;
    assert!(light.frame(&[[17, 23, 0]; 10])?);
    assert!(!light.recovering);
    assert!(light.pending.is_none());
    light.stop()
}
#[test]
fn armed_h6022_rechecks_identity_without_requiring_status() -> Result<(), String> {
    let (mut lamp, peer) = activated(LampMode::Zones)?;
    lamp.device.sku = "H6022";
    for id in ["DEMO", "DEMO", "other"] {
        lamp.checked = Instant::now() - Duration::from_secs(6);
        lamp.poll()?;
        let mut buf = [0; 512];
        let (n, addr) = peer.recv_from(&mut buf).map_err(io)?;
        assert_eq!(&buf[..n], DISCOVER);
        let reply =
            json!({"msg":{"cmd":"scan","data":{"ip":"127.0.0.1","sku":"H6022","device":id}}});
        peer.send_to(reply.to_string().as_bytes(), addr)
            .map_err(io)?;
        if id == "other" {
            assert!(lamp.poll().is_err() && lamp.activated.is_none());
        } else {
            lamp.poll()?;
            assert!(lamp.pending.is_none() && !lamp.recovering);
        }
    }
    expect_silence(&peer)
}
#[test]
fn contradictory_identity_blocks_data_and_restoration() -> Result<(), String> {
    for (sku, id) in [("H6008", "DEMO"), ("H61D3", "different")] {
        let (mut light, peer) = activated(LampMode::Zones)?;
        light.woke = true;
        let wrong = json!({"msg":{"cmd":"scan","data":{"ip":"127.0.0.1","sku":sku,"device":id}}});
        peer.send_to(
            wrong.to_string().as_bytes(),
            light.socket.local_addr().unwrap(),
        )
        .map_err(io)?;
        assert!(light.frame(&[[12, 34, 56]; 10]).is_err());
        assert!(!light.woke && light.activated.is_none());
        drop(light);
        expect_silence(&peer)?;
    }
    Ok(())
}
#[test]
fn lost_identity_stops_without_targeting_an_unverified_address() -> Result<(), String> {
    let (mut light, peer) = activated(LampMode::Zones)?;
    light.woke = true;
    light.recovering = true;
    light.pending = Some(Probe {
        kind: Question::Identity,
        attempt: 9,
        deadline: Instant::now(),
    });
    assert!(light.frame(&[[0, 0, 0]; 10]).is_err());
    assert!(light.stop().is_err());
    expect_silence(&peer)?;
    Ok(())
}
#[test]
fn loopback_only_enters_sends_and_restores_power_once() -> Result<(), String> {
    let (mut light, peer) = fixture()?;
    light.device.sku = "H6056";
    light.segments = 12;
    let mock = std::thread::spawn(move || {
        let mut powered = false;
        let mut messages = vec![];
        let mut raw = [0; 4096];
        for _ in 0..7 {
            let (n, address) = peer
                .recv_from(&mut raw)
                .expect("Simulated lamp expects a request");
            assert!(address.ip().is_loopback());
            let packet: Value = serde_json::from_slice(&raw[..n]).unwrap();
            let m = &packet["msg"];
            match m["cmd"].as_str().unwrap() {
                "turn" => {
                    powered = m["data"]["value"] == 1;
                    messages.push(if powered { "on" } else { "off" });
                }
                "devStatus" => {
                    messages.push("status");
                    reply_status(&peer, address, u8::from(powered));
                }
                "razer" => {
                    let data = STANDARD.decode(m["data"]["pt"].as_str().unwrap()).unwrap();
                    messages.push(match data.as_slice() {
                        [187, 0, 1, 177, 1, 10] => "enter",
                        [187, 0, 1, 177, 0, 11] => "exit",
                        _ => {
                            assert_eq!(STANDARD.encode(data), encode("H6056", &[[8, 7, 6]; 12]));
                            "colors"
                        }
                    });
                }
                other => panic!("Unexpected command {other}"),
            }
        }
        messages
    });
    assert!(light.start(false, LampMode::Zones, || Ok(())).is_err());
    light.start(true, LampMode::Zones, || Ok(()))?;
    assert!(light.frame(&[[8, 7, 6]; 12])?);
    assert!(!light.frame(&[[8, 7, 6]; 12])?);
    light.stop()?;
    light.stop()?;
    assert_eq!(
        mock.join().unwrap(),
        ["on", "status", "enter", "colors", "exit", "off", "status"]
    );
    Ok(())
}
#[test]
fn unrelated_devices_are_optional_but_a_broken_mapping_is_not_silenced() {
    assert!(
        Config::optional(r#"Device=[{"SkuId":"Other"}]"#, None)
            .unwrap()
            .is_none()
    );
    assert!(Config::optional(r#"Device=[{"SkuId":"H61D3"}]"#, None).is_err());
    assert!(Config::optional(r#"Device=[]"#, None).unwrap().is_none());
    assert!(Config::optional("Device=[", None).is_err());
}
fn mapping(data: &str, selected: Option<[u8; 32]>) -> Option<Config> {
    Config::optional(data, selected).ok().flatten()
}
#[test]
fn parses_mapping_by_segment_and_rejects_ambiguity() {
    let d = json!({"SkuId":"H61D3","SegmentNums":10,"IsSupportedLAN":true,"IsLanOn":true,"DeviceId":"local"});
    let regions=(0..10).map(|i|json!({"areaIndex":i,"startColIndex":i,"startRowIndex":0,"colSpanCount":1,"rowSpanCount":1})).collect::<Vec<_>>();
    let segments = (0..10)
        .rev()
        .map(|i| json!({"segmentIndex":i+1,"areaIndex":i}))
        .collect::<Vec<_>>();
    let mut g = json!({"on":1,"brightness":80,"templates":[{"areaSettings":regions}],"devices":[{"sku":"H61D3","device":"local","brightness":50,"segments":segments}]});
    let parse = |group: &Value| mapping(&format!("Device=[{d}]\nDreamviewList=[{group}]"), None);
    let cfg = parse(&g).unwrap();
    assert_eq!(cfg.areas[2], [2, 0, 1, 1]);
    let mut other = d.clone();
    other["DeviceId"] = "other".into();
    let list = format!("Device=[{d},{other}]\nDreamviewList=[{g}]");
    assert!(mapping(&list, fingerprint("local")).is_some());
    assert!(mapping(&list, fingerprint("other")).is_none());
    assert_eq!(cfg.brightness, 40);
    assert!(mapping(&format!("Device=[{d},{d}]\nDreamviewList=[{g}]"), None).is_none());
    g["devices"][0]["segments"][3]["segmentIndex"] = 1.into();
    assert!(parse(&g).is_none());
}
fn desktop(sku: &str, n: usize) -> String {
    let device =
        json!({"SkuId":sku,"SegmentNums":n,"IsSupportedLAN":true,"IsLanOn":true,"DeviceId":"DEMO"});
    let regions = (0..2).map(|i| json!({"areaIndex":i,"startColIndex":i,"startRowIndex":0,"colSpanCount":1,"rowSpanCount":1})).collect::<Vec<_>>();
    let segments = (0..n)
        .rev()
        .map(|i| json!({"segmentIndex":i+1,"areaIndex":i%2}))
        .collect::<Vec<_>>();
    let group = json!({"on":1,"templates":[{"areaSettings":regions}],"devices":[{"sku":sku,"device":"DEMO","segments":segments}]});
    format!("Device=[{device}]\nDreamviewList=[{group}]")
}
#[test]
fn desktop_count_is_local_to_the_device() {
    let cfg = mapping(&desktop("H6056", 12), None).unwrap();
    assert_eq!(cfg.areas.len(), 12);
    let reference = binding().device;
    assert!(reference.segments(Some(&cfg)).is_err());
    let mut legacy = serde_json::to_value(mapping(&desktop("H61D3", 10), None).unwrap()).unwrap();
    legacy.as_object_mut().unwrap().remove("sku");
    let restored: Config = serde_json::from_value(legacy).unwrap();
    assert_eq!(reference.segments(Some(&restored)).unwrap(), 10);
    assert!(
        mapping(
            &desktop("H6056", 12).replace("\"IsLanOn\":true", "\"IsLanOn\":false"),
            None
        )
        .is_none()
    );
    for (sku, n) in [
        ("H6008", 10),
        ("H61D3", 9),
        ("H6056", 13),
        ("H61F2", 21),
        ("H7057", 1),
        ("H61D4", 256),
    ] {
        assert!(mapping(&desktop(sku, n), None).is_none());
    }
}
#[test]
fn raw_channel_sends_only_the_paired_layout() -> Result<(), String> {
    let mut seen = std::collections::HashSet::new();
    let mut desktop_only = 0;
    let addr = binding().device.addr;
    for sku in pairing::dreamview().chain(["H70C4"]) {
        assert!(seen.insert(sku));
        // Deux zones constituent un cas de test, jamais une valeur attribuée au modèle.
        let n = match sku {
            "H7057" => 4,
            "H61D3" => 10,
            "H6056" => 12,
            "H61F2" => 20,
            "H61A0" => 42,
            "H6022" => 132,
            "H70C4" => 200,
            "H61D4" => MAX_SEGMENTS,
            _ => 2,
        };
        let scan = json!({"cmd":"scan","data":{"ip":addr,"sku":sku,"device":"DEMO"}});
        let device = Device::parse(&scan, addr).unwrap();
        if device.segments(None).is_err() {
            desktop_only += 1;
        }
        let mut b = Binding {
            device,
            ..binding()
        };
        let cfg = if sku == "H70C4" {
            b.layout = ZoneMap::Raw(200);
            Config::for_lamp(Some(b))?
        } else {
            mapping(&desktop(sku, n), Some(device.id)).unwrap()
        };
        let (mut lamp, peer) = activated(LampMode::Zones)?;
        lamp.device.sku = sku;
        lamp.layout = b.layout;
        lamp.segments = b.segments(Some(&cfg))?;
        assert!(lamp.supports_zones());
        let colors = (0..n).map(|i| [i as u8, 5, 255]).collect::<Vec<_>>();
        assert!(lamp.frame(&colors[1..]).is_err());
        assert!(lamp.frame(&colors)? && !lamp.frame(&colors)?);
        if sku == "H6022" {
            assert!(!lamp.frame(&vec![[2; 3]; n])?);
        }
        let mut packet = [0; 1472];
        let (len, _) = peer.recv_from(&mut packet).map_err(io)?;
        let msg: Value = serde_json::from_slice(&packet[..len]).unwrap();
        assert_eq!(msg["msg"]["cmd"], "razer");
        let raw = STANDARD
            .decode(msg["msg"]["data"]["pt"].as_str().unwrap())
            .unwrap();
        assert_eq!((raw[0], raw[3], raw[5] as usize), (187, 176, n));
        assert_eq!(u16::from_be_bytes([raw[1], raw[2]]) as usize, 2 + 3 * n);
        assert_eq!(&raw[6..raw.len() - 1], colors.as_flattened());
        assert_eq!(raw.iter().fold(0, |a, b| a ^ b), 0);
        expect_silence(&peer)?;
        lamp.stop()?;
    }
    assert_eq!((seen.len(), desktop_only), (143, 17));
    Ok(())
}

#[test]
fn dreamview_known_packet() {
    let colors = [[0, 1, 2]; 10];
    let packet = STANDARD.decode(encode("H61D3", &colors)).unwrap();
    assert_eq!(packet.len(), 37);
    assert_eq!(&packet[..9], &[187, 0, 32, 176, 1, 10, 0, 1, 2]);
    assert_eq!(packet[36], 0x20);
    assert_eq!(packet.iter().fold(0u8, |a, b| a ^ b), 0);
}
#[test]
fn regions_do_not_overflow() {
    let bad =
        serde_json::json!({"startColIndex":10,"startRowIndex":8,"colSpanCount":3,"rowSpanCount":1});
    assert!(region(&bad).is_none());
    assert!(region(&serde_json::json!({})).is_none());
}

#[test]
fn listed_models_answer_the_public_scan_and_never_inherit_zones() -> Result<(), String> {
    let sender = Ipv4Addr::new(192, 168, 0, 51);
    let (mut light, peer) = fixture()?;
    let mut seen = std::collections::HashSet::new();
    for sku in pairing::models() {
        assert!(seen.insert(sku));
        let msg = json!({"cmd":"scan","data":{"ip":sender,"sku":sku,"device":"demo"}});
        let device = Device::parse(&msg, sender).unwrap();
        assert!(!contradicts(&msg, device));
        assert!(Device::parse(&msg, Ipv4Addr::new(192, 168, 0, 52)).is_none());
        assert_eq!(device.id, light.device.id);
        let b = Binding {
            device,
            layout: ZoneMap::Blend(2),
            ..binding()
        };
        let cfg = Config::for_lamp(Some(b))?;
        light.device.sku = sku;
        light.layout = b.layout;
        light.segments = b.segments(Some(&cfg))?;
        assert_eq!(light.segments, 0);
        light.level = 80;
        assert!(light.start(true, LampMode::Zones, || Ok(())).is_err());
        light.on = true;
        light.original = Some(Original {
            color: [10, 20, 30],
            kelvin: 3900,
        });
        light.start(false, LampMode::Solid, || Ok(()))?;
        assert!(light.frame(&[[180, 80, 30], [220, 100, 36]])?);
        assert!(!light.frame(&[[1, 2, 3]; 2])?);
        light.stop()?;
        let mut buf = [0; 1024];
        for (r, g, b, k, level) in [(200, 90, 33, 0, 34), (10, 20, 30, 3900, 80)] {
            let (n, _) = peer.recv_from(&mut buf).map_err(io)?;
            let packet: Value = serde_json::from_slice(&buf[..n]).unwrap();
            if matches!(sku, "H7012" | "H7013") {
                assert_eq!(
                    packet["msg"],
                    json!({"cmd":"brightness","data":{"value":level}})
                );
            } else {
                assert_eq!(
                    packet["msg"],
                    json!({"cmd":"colorwc","data":{"color":{"r":r,"g":g,"b":b},"colorTemInKelvin":k}})
                );
            }
        }
    }
    assert_eq!(seen.len(), 301);
    expect_silence(&peer)
}

#[test]
fn changing_the_advertised_ip_cannot_hide_a_replacement() {
    let device = fixture().unwrap().0.device;
    let mut msg = json!({"cmd":"scan","data":{"ip":device.addr,"sku":device.sku,"device":"DEMO"}});
    assert!(!contradicts(&msg, device));
    msg["data"]["ip"] = "192.168.0.50".into();
    assert!(contradicts(&msg, device));
}

#[test]
fn local_zone_modes_are_limited_to_the_paired_sku() {
    let mut b = binding();
    b.device.sku = "H6008";
    assert!(b.layouts().contains(&ZoneMap::Blend(4)));
    assert!(
        !b.layouts()
            .iter()
            .any(|m| matches!(m, ZoneMap::Mask(_) | ZoneMap::Raw(_)))
    );
    b.layout = ZoneMap::Blend(4);
    let cfg = Config::for_lamp(Some(b)).unwrap();
    assert_eq!(
        cfg.areas,
        [[0, 0, 3, 9], [3, 0, 3, 9], [6, 0, 3, 9], [9, 0, 3, 9]]
    );
    assert_eq!(b.segments(Some(&cfg)), Ok(0));
    b.layout = ZoneMap::Mask(7);
    assert!(Config::for_lamp(Some(b)).is_err());
    b.device.sku = "H6076";
    assert!(b.segments(Some(&cfg)).is_err());
    let lamp = Config::for_lamp(Some(b)).unwrap();
    assert_eq!(b.segments(Some(&lamp)), Ok(7));
    b.device.id = fingerprint("OTHER").unwrap();
    assert!(b.segments(Some(&lamp)).is_err());
    b.layout = ZoneMap::Raw(200);
    b.device.sku = "H70C4";
    assert!(
        Config::for_lamp(Some(b))
            .unwrap()
            .areas
            .iter()
            .all(|&a| crate::engine::fits_grid(a, [12, 9]))
    );
    b.device.sku = "H70C5";
    assert!(Config::for_lamp(Some(b)).is_err());
    b.layout = ZoneMap::Blend(4);
    b.device.sku = "H6609";
    assert!(Config::for_lamp(Some(b)).is_err());
}
#[test]
fn masked_lights_send_bounded_batches_then_restore_solid() -> Result<(), String> {
    let mut count = 0;
    for sku in pairing::models() {
        let mut b = binding();
        b.device.sku = sku;
        let Some(map) = b
            .layouts()
            .into_iter()
            .find(|m| matches!(m, ZoneMap::Mask(_)))
        else {
            continue;
        };
        count += 1;
        b.layout = map;
        let cfg = Config::for_lamp(Some(b))?;
        let n = b.segments(Some(&cfg))?;
        let (mut lamp, peer) = fixture()?;
        lamp.device.sku = sku;
        lamp.segments = n;
        lamp.layout = map;
        lamp.on = true;
        assert!(lamp.start(false, LampMode::Zones, || Ok(())).is_err());
        lamp.original = Some(Original {
            color: [3, 4, 5],
            kelvin: 0,
        });
        lamp.start(false, LampMode::Zones, || Ok(()))?;
        let colors = (0..n).map(|i| [i as u8, 7, 11]).collect::<Vec<_>>();
        let mut buffer = [0; 1024];
        let mut next = || -> Value {
            let (size, _) = peer.recv_from(&mut buffer).unwrap();
            serde_json::from_slice(&buffer[..size]).unwrap()
        };
        let mut seen = 0;
        while seen < n {
            assert!(lamp.frame(&colors)?);
            assert!(!lamp.frame(&colors)?);
            let msg = next();
            assert_eq!(msg["msg"]["cmd"], "ptReal");
            let batch = msg["msg"]["data"]["command"].as_array().unwrap();
            assert!((1..=12).contains(&batch.len()));
            if matches!(sku, "H70C4" | "H6076") {
                assert_eq!(batch.len(), 1, "{sku}");
            }
            for command in batch {
                let raw = STANDARD.decode(command.as_str().unwrap()).unwrap();
                assert_eq!(raw.len(), 20);
                assert_eq!(&raw[..4], &[0x33, 5, 0x15, 1]);
                assert_eq!(&raw[4..7], &colors[seen]);
                assert_eq!(&raw[7..12], &[0; 5]);
                assert_eq!(&raw[12..19], &(1u64 << seen).to_le_bytes()[..7]);
                assert_eq!(raw.iter().fold(0, |a, b| a ^ b), 0);
                seen += 1;
            }
            let step = if matches!(sku, "H70C4" | "H6076") {
                50
            } else {
                200
            };
            lamp.last_frame.as_mut().unwrap().1 -= Duration::from_millis(step);
        }
        assert!(!lamp.frame(&colors)?);
        lamp.stop()?;
        assert_eq!(next()["msg"]["data"]["color"]["r"], 3);
        expect_silence(&peer)?;
    }
    assert_eq!(count, 32);
    Ok(())
}

#[test]
fn warm_white_requires_explicit_zones_and_restores_brightness() -> Result<(), String> {
    let (mut lamp, peer) = fixture()?;
    lamp.device.sku = "H7013";
    lamp.on = true;
    lamp.level = 42;
    lamp.segments = 0;
    assert!(lamp.start(false, LampMode::Solid, || Ok(())).is_err());
    lamp.layout = ZoneMap::Blend(2);
    lamp.start(false, LampMode::Solid, || Ok(()))?;
    assert!(lamp.frame(&[[255; 3]]).is_err());
    assert!(lamp.frame(&[[255; 3], [0; 3]])?);
    assert!(!lamp.frame(&[[255; 3]; 2])?);
    lamp.stop()?;
    for level in [21, 42] {
        let mut buf = [0; 256];
        let (n, _) = peer.recv_from(&mut buf).map_err(io)?;
        let reply: Value = serde_json::from_slice(&buf[..n]).unwrap();
        assert_eq!(
            reply["msg"],
            json!({"cmd":"brightness","data":{"value":level}})
        );
    }
    expect_silence(&peer)
}
