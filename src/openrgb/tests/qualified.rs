//! Rejoue les descripteurs du SDK 6 sur un serveur éphémère, sans matériel.
use super::*;
use crate::{engine, lan::Mapping};

#[derive(Clone)]
struct Sample {
    name: &'static str,
    data: Vec<u8>,
    leds: usize,
}

fn packets(wire: &[u8]) -> Vec<&[u8]> {
    let mut packets = Vec::new();
    let mut c = Cursor(wire);
    while !c.0.is_empty() {
        let len = Cursor(c.0).u32().unwrap() as usize;
        assert!(len >= 10);
        packets.push(c.take(len).unwrap());
    }
    packets
}

fn samples(table: &'static str, wire: &[u8]) -> Vec<Sample> {
    let packets = packets(wire);
    let mut samples = Vec::new();
    let mut ids = BTreeSet::new();
    for row in table.lines().skip(1) {
        let mut fields = row.split('\t');
        let name = fields.next().unwrap();
        let leds = fields.next_back().unwrap().parse().unwrap();
        let index: usize = fields.next_back().unwrap().parse().unwrap();
        let source: usize = fields.next_back().unwrap().parse().unwrap();
        assert!(
            source > 0 && ids.insert(fields.next_back().unwrap()),
            "{row}"
        );
        // Seuls la taille et le nom changent entre deux modèles d'un même groupe.
        let base = packets[index];
        let mut data = base[..8].to_vec();
        string(&mut data, name);
        let old = Cursor(&base[8..]).count().unwrap();
        data.extend(&base[10 + old..]);
        let size = data.len() as u32;
        data[..4].copy_from_slice(&size.to_le_bytes());
        samples.push(Sample { name, data, leds });
    }
    samples
}

fn announce(s: &mut TcpStream, devices: &[Sample]) {
    let mut body = (devices.len() as u32).to_le_bytes().to_vec();
    for i in 0..devices.len() {
        body.extend((37 + i as u32).to_le_bytes());
    }
    request(s, 0, 0, &[], Some(&body), 0);
    for (i, sample) in devices.iter().enumerate() {
        describe(s, 37 + i as u32, sample.data.clone());
    }
}

fn graphics() -> Vec<Sample> {
    samples(
        include_str!("../graphics.tsv"),
        include_bytes!("../../../tools/tests/fixtures/openrgb/graphics.bin"),
    )
}

fn studio_devices() -> Vec<&'static [u8]> {
    packets(include_bytes!(
        "../../../tools/tests/fixtures/openrgb/studio_devices.bin"
    ))
}

pub(crate) fn razer_inventory() -> Inventory {
    razer_server().inventory()
}
fn razer_server() -> Server {
    let (server, peer) = mock_sdk(|s| {
        request(
            s,
            0,
            0,
            &[],
            Some(&[4u32, 1, 2, 3, 4].map(u32::to_le_bytes).concat()),
            0,
        );
        for (i, data) in studio_devices()[..4].iter().enumerate() {
            describe(s, i as u32 + 1, data.to_vec());
        }
    });
    peer.join().unwrap();
    server
}

#[test]
fn studio_colors_follow_the_native_slots_without_changing_direct_or_brightness() {
    let mut inventory = razer_inventory();
    let mut scene = engine::Frame::new();
    for (p, n) in inventory.direct.iter_mut().zip([112, 1, 15]) {
        p.mapping = Some(direct::Map::Studio);
        scene.insert(
            p.studio.unwrap().into(),
            (0..n).map(|i| [i, 7, 25]).collect(),
        );
    }
    let mut server = razer_server();
    server.confirm(Some(&inventory), 0, |_| true).unwrap();
    assert_eq!(server.devices(), ["keyboard", "pad", "base"]);
    server.direct[0].mapping = Some(direct::Map::Layout(false));
    assert_eq!(server.devices()[0], "Direct #1");
    let mut bindings = inventory
        .direct
        .iter()
        .filter_map(direct::Binding::selected)
        .collect::<Vec<_>>();
    let colors = direct::select(
        &mut bindings,
        &scene,
        &engine::Picture::new(0, 0),
        15,
        Instant::now(),
    )
    .unwrap();
    let native = crate::usb::frame(
        crate::usb::Device::Keyboard,
        std::slice::from_ref(&scene["keyboard"]),
    )
    .unwrap();
    assert_eq!(
        colors[0].1.as_flattened(),
        native
            .iter()
            .flat_map(|p| p.data[14..80].iter().copied())
            .collect::<Vec<_>>()
    );
    assert_eq!(colors[1].1, scene["pad"]);
    assert_eq!(colors[2].1, scene["base"]);
    let devices = studio_devices();
    for i in [4, 5, 9] {
        assert!(direct::candidate(5, devices[i]).unwrap().is_none());
    }
    assert!(Descriptor::parse(9, devices[9]).unwrap().caps.govee);
    for (i, key) in [(6, "gpu"), (7, "ram89"), (8, "ram91")] {
        assert_eq!(parse(devices[i]).unwrap().unwrap().0, key);
    }
}

fn components() -> Vec<Sample> {
    samples(
        include_str!("../components.tsv"),
        include_bytes!("../../../tools/tests/fixtures/openrgb/components.bin"),
    )
}

pub(crate) fn memory_and_fans() -> (Server, thread::JoinHandle<()>) {
    let mut devices = components();
    devices.retain(|s| {
        matches!(
            s.name,
            "Corsair Dominator Platinum RGB DDR4" | "Corsair iCUE Link System Hub"
        )
    });
    mock_sdk(move |s| {
        announce(s, &devices);
        assert_eq!(s.read(&mut [0]).unwrap(), 0, "Write before authorization");
    })
}

pub(crate) fn delayed_gpu(
    hold: impl FnOnce() + Send + 'static,
) -> (Server, thread::JoinHandle<()>) {
    mock_sdk(move |s| {
        let list = [2u32, 37, 38].map(u32::to_le_bytes).concat();
        request(s, 0, 0, &[], Some(&list), 0);
        describe(s, 37, direct_gpu());
        describe(s, 38, components().remove(0).data);
        request(s, 37, 1100, &[], None, 0);
        assert_eq!(s.peek(&mut [0]).unwrap(), 1);
        hold();
        let rgb = [14, 0, 0, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0];
        request(s, 37, 1050, &rgb, None, 0);
        assert_eq!(
            s.read(&mut [0]).unwrap(),
            0,
            "RAM transmission after conflict"
        );
    })
}

fn reject_changes(data: &[u8], markers: &[(&[u8], usize, u8)]) {
    for &(marker, offset, mask) in markers {
        let pos = data
            .windows(marker.len())
            .position(|v| v == marker)
            .unwrap();
        let mut bytes = data.to_vec();
        bytes[pos + offset] ^= mask;
        assert!(
            !matches!(direct::candidate(1, &bytes), Ok(Some(_))),
            "{marker:?}"
        );
    }
}

#[test]
fn graphics_cannot_borrow_another_models_bus_or_firmware() {
    let cards = graphics();
    for (name, from, to) in [
        ("Gigabyte GeForce GTX 1060 G1 Gaming OC", "0x47", "0x55"),
        (
            "ASUS ROG STRIX GeForce RTX 4070 SUPER Gaming OC",
            "0008",
            "1107",
        ),
        ("MSI GeForce RTX 4090 Gaming X Trio", "4090", "9999"),
    ] {
        let mut bytes = cards.iter().find(|s| s.name == name).unwrap().data.clone();
        let at = bytes.windows(4).position(|b| b == from.as_bytes()).unwrap();
        bytes[at..at + 4].copy_from_slice(to.as_bytes());
        assert!(direct::candidate(7, &bytes).unwrap().is_none(), "{name}");
    }
}

#[test]
fn the_graphics_model_alone_cannot_authorize_output() {
    let cards = graphics();
    let card = |name| &cards.iter().find(|s| s.name == name).unwrap().data;
    let msi = card("MSI GeForce RTX 4090 Gaming X Trio");
    reject_changes(
        msi,
        &[
            (b"MSI GeForce", 5, 1),
            (b"MSI\0", 0, 1),
            (b"0x68", 0, 1),
            (b"Direct\0", 7, 32),
            (b"Direct\0", 47, 1),
            (&msi[msi.len() - 12..], 0, 1),
            (&msi[..8], 4, 4),
        ],
    );
    reject_changes(
        card("Gigabyte AORUS GeForce RTX 4080 MASTER"),
        &[
            (b"GPU zone 1\0", 11, 1),
            (b"GPU zone 1\0", 15, 1),
            (b"GPU zone 5\0", 23, 1),
            (b"GPU zone 1\0", 31, 1),
            (b"GPU zone 1\0", 35, 1),
        ],
    );
    reject_changes(
        card("ASUS ROG ASTRAL GeForce RTX 5080 OC"),
        &[(b"E6K5-1113", 8, 1)],
    );
}

#[test]
fn memory_and_fan_lighting_require_the_right_bus_and_every_zone() {
    let devices = components();
    let card = |name| &devices.iter().find(|s| s.name == name).unwrap().data;
    let ram = card("Corsair Dominator Platinum RGB DDR4");
    reject_changes(
        ram,
        &[
            (b"DRAM RGB", 0, 1),
            (b"0x59", 3, 8),
            (b"Corsair DRAM\0", 25, 1),
            (&ram[..8], 4, 5),
        ],
    );
    let hub = card("Corsair iCUE Link System Hub");
    reject_changes(
        hub,
        &[
            (b"HID: ", 0, 1),
            (b"iCUE LINK RX RGB MAX", 10, 1),
            (b"iCUE LINK QX RGB\0", 29, 1),
            (&hub[..8], 4, 6),
            (&hub[..8], 4, 8),
        ],
    );
}

fn peripherals() -> Vec<Sample> {
    samples(
        include_str!("../../../tools/tests/fixtures/openrgb/peripherals.tsv"),
        include_bytes!("../../../tools/tests/fixtures/openrgb/peripherals.bin"),
    )
}

#[test]
fn other_lights_need_positive_local_hid_and_zone_evidence() {
    let mut bytes = peripherals()
        .into_iter()
        .find(|s| s.name == "ASUS ROG Balteus")
        .unwrap()
        .data;
    for kind in [11, 12, 15, 16, 17, 20] {
        bytes[4] = kind;
        assert!(
            direct::candidate(9, &bytes)
                .unwrap()
                .unwrap()
                .mapping
                .is_none()
        );
        reject_changes(
            &bytes,
            &[
                (b"HID: ", 0, 1),
                (b"Direct\0", 7, 32),
                (&bytes[bytes.len() - 12..], 0, 1),
            ],
        );
    }
}

#[test]
fn keys_keep_their_rows_and_each_fan_or_strip_restarts_the_pattern() {
    let devices = [peripherals(), components()].concat();
    let mut pic = engine::Picture::new(0, 0);
    let image = (0..engine::PIXELS)
        .map(|i| [(i % engine::WIDTH) as u8, (i / engine::WIDTH) as u8, 0])
        .collect::<Vec<_>>();
    pic.update(&image);
    let paint = |name, reverse| {
        let fixture = devices.iter().find(|s| s.name == name).unwrap();
        let mut peer = direct::candidate(7, &fixture.data).unwrap().unwrap();
        peer.mapping = Some(direct::Map::Layout(reverse));
        let mut b = [direct::Binding::selected(&peer).unwrap()];
        direct::select(&mut b, &Default::default(), &pic, 100, Instant::now())
            .unwrap()
            .pop()
            .unwrap()
            .1
    };
    let keys = paint("SteelSeries Apex 7", false);
    assert_eq!((keys[37], keys[0]), ([3, 8, 0], [18, 58, 0]));
    assert_eq!(paint("SteelSeries Apex 7", true)[37], [156, 8, 0]);
    let fans = paint("Corsair iCUE Link System Hub", false);
    assert_eq!([0, 18, 52, 60].map(|i| fans[i]), [[0, 0, 0]; 4]);
    let strips = paint("Nollie 8CH", false);
    assert_eq!([0, 3, 25].map(|i| strips[i][0]), [26, 3, 16]);
}

#[test]
fn every_listed_model_requires_selection_and_gets_only_acknowledged_colors() {
    let mut devices = peripherals();
    devices.extend(graphics());
    devices.extend(components());
    let names: BTreeSet<_> = devices
        .iter()
        .map(|s| s.name.to_ascii_lowercase())
        .collect();
    assert_eq!((names.len(), devices.len()), (264, 264));
    let mut pic = engine::Picture::new(0, 0);
    pic.update(&vec![[34, 70, 118]; engine::PIXELS]);
    for batch in devices.chunks(direct::LIMIT) {
        let probe = batch.to_owned();
        let mut list = probe_peer(move |s| announce(s, &probe)).unwrap();
        assert_eq!(list.active_targets(), 0);
        assert!(list.validate(0, |_| true).is_err());
        assert_eq!(list.direct.len(), batch.len(), "{}", batch[0].name);
        for (peer, sample) in list.direct.iter_mut().zip(batch) {
            assert_eq!((peer.name.as_str(), peer.leds), (sample.name, sample.leds));
            peer.mapping = Some(if peer.layout_name().is_some() {
                direct::Map::Layout(false)
            } else {
                direct::Map::Strip(Mapping::Center, false)
            });
        }
        let expected = batch.to_owned();
        let (mut server, worker) = mock_sdk(move |s| {
            announce(s, &expected);
            for (i, sample) in expected.iter().enumerate() {
                let mut packet = ((6 + 4 * sample.leds) as u32).to_le_bytes().to_vec();
                packet.extend((sample.leds as u16).to_le_bytes());
                packet.extend([17, 35, 59, 0].repeat(sample.leds));
                request(s, 37 + i as u32, 1050, &packet, None, 0);
            }
            assert_eq!(s.read(&mut [0]).unwrap(), 0);
        });
        assert!(server.confirm(Some(&list), 31, |_| true).is_err());
        server.confirm(Some(&list), 0, |_| false).unwrap();
        let mut bindings = server
            .direct
            .iter()
            .filter_map(direct::Binding::selected)
            .collect::<Vec<_>>();
        let frame =
            direct::select(&mut bindings, &Default::default(), &pic, 50, Instant::now()).unwrap();
        server.send_direct(&frame, || false).unwrap();
        assert_eq!(server.stats.direct_frames, batch.len() as u64);
        drop(server);
        worker.join().unwrap();
    }
}
