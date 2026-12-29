//! Encodeurs purs. Tous les tampons commencent par l’identifiant de rapport HID.
//! Les profils décrivent uniquement les cinq modèles vérifiés sur ce poste.

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Device {
    Keyboard,
    Pad,
    Base,
    Argb,
    Board,
}
#[derive(Debug)]
pub struct Report {
    pub interface: i32,
    pub feature: bool,
    pub data: Vec<u8>,
    pub pause_ms: u64,
}

// BlackWidow V4 X. Chaque bit correspond à une colonne du rapport de 22 DEL.
// Les trous sont transmis en noir, sans échantillon supplémentaire sur le canevas.
const ROWS: [u32; 6] = [
    0x03ffff & !(1 << 2),
    0x3fffff,
    0x3fffff,
    0x007fff | (7 << 18),
    0x001fff | (1 << 14) | (1 << 16) | (15 << 18),
    0x00000f | (1 << 7) | (127 << 11) | (1 << 19) | (1 << 20),
];

pub fn size(device: Device, channel: usize) -> [u16; 2] {
    match (device, channel) {
        (Device::Keyboard, 0) => [23, 6],
        (Device::Pad, 0) => [8, 3],
        (Device::Base, 0) => [5, 6],
        (Device::Argb, 0..=5) | (Device::Board, 0..=2) => [40, 1],
        (Device::Board, 3) => [1, 1],
        _ => [0, 0],
    }
}

pub fn points(device: Device, channel: usize) -> Vec<[u16; 2]> {
    let [width, _] = size(device, channel);
    if width == 0 {
        return vec![];
    }
    match device {
        Device::Keyboard => {
            let mut out = Vec::new();
            for (y, mask) in ROWS.into_iter().enumerate() {
                for x in 0..22 {
                    if mask & (1 << x) == 0 {
                        continue;
                    }
                    let column = match (y, x) {
                        (0, 7..) | (5, 7..=17) | (5, 20) | (1..=3, 15..) | (4, 16..) => x + 1,
                        (4, 14) => 13,
                        _ => x,
                    };
                    out.push([column, y as u16]);
                }
            }
            out
        }
        Device::Pad => vec![[4, 2]],
        Device::Base => (0..6)
            .map(|y| [0, y])
            .chain((1..4).map(|x| [x, 5]))
            .chain((0..6).rev().map(|y| [4, y]))
            .collect(),
        _ => (0..width).map(|x| [x, 0]).collect(),
    }
}

fn razer(interface: i32, command: u8, args: &[u8], pause_ms: u64) -> Report {
    let mut data = vec![0; 91];
    data[2] = 0x1f;
    data[6..9].copy_from_slice(&[args.len() as u8, 0x0f, command]);
    data[9..9 + args.len()].copy_from_slice(args);
    data[89] = data[3..89].iter().fold(0, |crc, b| crc ^ b);
    Report {
        interface,
        feature: true,
        data,
        pause_ms,
    }
}

pub fn init(device: Device) -> Vec<Report> {
    // Effet personnalisé en RAM. Le contrôleur ARGB conserve sa configuration
    // existante, son mode et ses niveaux de luminosité.
    let (interface, a, b) = match device {
        Device::Keyboard => (2, 0, 1),
        Device::Base => (0, 0, 0),
        Device::Argb => (0, 3, 0x88),
        _ => return vec![],
    };
    vec![razer(interface, 2, &[0, 0, 8, a, b, 0], 10)]
}

fn matrix(interface: i32, row: u8, colors: &[[u8; 3]]) -> Report {
    let mut args = vec![0, 0, row, 0, colors.len() as u8 - 1];
    args.extend_from_slice(colors.as_flattened());
    razer(interface, 3, &args, 1)
}

pub(crate) fn keyboard_slots() -> [bool; 132] {
    std::array::from_fn(|i| ROWS[i / 22] & (1 << (i % 22)) != 0)
}

pub(crate) fn keyboard_grid(colors: &[[u8; 3]]) -> Option<[[u8; 3]; 132]> {
    if colors.len() != 112 {
        return None;
    }
    let mut keys = colors.iter();
    Some(keyboard_slots().map(|key| {
        if key {
            *keys.next().expect("nombre de touches validé")
        } else {
            [0; 3]
        }
    }))
}

fn keyboard(colors: &[[u8; 3]]) -> Vec<Report> {
    keyboard_grid(colors)
        .expect("nombre de touches validé")
        .as_chunks::<22>()
        .0
        .iter()
        .enumerate()
        .map(|(row, pixels)| matrix(2, row as u8, pixels))
        .collect()
}

fn argb(channels: &[Vec<[u8; 3]>]) -> Vec<Report> {
    channels
        .iter()
        .enumerate()
        .map(|(i, pixels)| {
            let mut data = vec![0; 321];
            let ch = i as u8;
            // Le bit 7 déclenche l’affichage simultané des six canaux.
            data[..6].copy_from_slice(&[0, if ch == 5 { 0x84 } else { 4 }, ch, ch, 0, 40]);
            data[6..126].copy_from_slice(pixels.as_flattened());
            Report {
                interface: 1,
                feature: true,
                data,
                pause_ms: 0,
            }
        })
        .collect()
}

fn board(channels: &[Vec<[u8; 3]>]) -> Vec<Report> {
    // Z690-C/ac avec RGB1 et ARGB1 à ARGB3 actifs, sans zone intégrée.
    // 303 pixels transmis (18 + 15 × 19), dont 80 réservés par port ARGB.
    let mut pixels = [[0; 3]; 303];
    pixels[0] = channels[3][0];
    for (slot, colors) in pixels[1..241]
        .as_chunks_mut::<80>()
        .0
        .iter_mut()
        .zip(channels)
    {
        slot[..40].copy_from_slice(colors);
    }
    let packet = |header: &[u8], rgb: &[[u8; 3]]| {
        let mut data = vec![0; 65];
        data[..header.len()].copy_from_slice(header);
        data[header.len()..header.len() + rgb.len() * 3].copy_from_slice(rgb.as_flattened());
        Report {
            interface: 0,
            feature: false,
            data,
            pause_ms: 0,
        }
    };
    let first = packet(&[0, 16, 0, 255, 0xe3, 0, 0, 0x2f, 1], &pixels[..18]);
    std::iter::once(first)
        .chain(
            pixels[18..]
                .as_chunks::<19>()
                .0
                .iter()
                .map(|part| packet(&[0, 16, 0, 255, 0xe4], part)),
        )
        .collect()
}

pub fn frame(device: Device, channels: &[Vec<[u8; 3]>]) -> Result<Vec<Report>, String> {
    let counts: &[usize] = match device {
        Device::Keyboard => &[112],
        Device::Pad => &[1],
        Device::Base => &[15],
        Device::Argb => &[40; 6],
        Device::Board => &[40, 40, 40, 1],
    };
    if channels.iter().map(Vec::len).ne(counts.iter().copied()) {
        return Err(format!("Écriture USB impossible ({device:?}, {counts:?})."));
    }
    Ok(match device {
        Device::Keyboard => keyboard(&channels[0]),
        Device::Base | Device::Pad => vec![matrix(0, 0, &channels[0])],
        Device::Argb => argb(channels),
        Device::Board => board(channels),
    })
}
#[cfg(test)]
mod tests {
    use super::{Device::*, *};

    #[test]
    fn geometry() {
        for (d, n, wh) in [
            (Keyboard, 112, [23, 6]),
            (Pad, 1, [8, 3]),
            (Base, 15, [5, 6]),
            (Argb, 40, [40, 1]),
            (Board, 40, [40, 1]),
        ] {
            assert_eq!(size(d, 0), wh);
            let p = points(d, 0);
            assert_eq!(p.len(), n);
            assert!(p.iter().all(|&[x, y]| x < wh[0] && y < wh[1]));
            assert!(points(d, usize::MAX).is_empty());
        }
        assert_eq!(points(Pad, 0), [[4, 2]]);
        assert_eq!(points(Base, 0)[9], [4, 5]);
        assert_eq!(points(Keyboard, 0)[102], [8, 5]);
        assert_eq!(points(Board, 3), [[0, 0]]);
    }
    #[test]
    fn razer_short_reports() {
        for (d, n, interface) in [(Keyboard, 112, 2), (Pad, 1, 0), (Base, 15, 0)] {
            let packets = frame(d, &[vec![[1, 2, 4]; n]]).unwrap();
            assert_eq!(packets.len(), if d == Keyboard { 6 } else { 1 });
            for (row, r) in packets.iter().enumerate() {
                assert!(r.feature);
                assert_eq!(r.interface, interface);
                assert_eq!(r.data.len(), 91);
                assert_eq!(&r.data[..6], [0, 0, 31, 0, 0, 0]);
                assert_eq!(&r.data[7..13], [15, 3, 0, 0, row as u8, 0]);
                assert_eq!(&r.data[14..17], [1, 2, 4]);
                assert_eq!(r.data[3..90].iter().fold(0, |a, b| a ^ b), 0);
            }
            match d {
                Keyboard => {
                    assert_eq!(packets[0].data[13], 21);
                    assert_eq!(&packets[0].data[20..26], [0, 0, 0, 1, 2, 4]);
                    assert_eq!(&packets[5].data[74..80], [1, 2, 4, 0, 0, 0]);
                }
                Pad => assert_eq!(packets[0].data[89], 3),
                Base => assert_eq!(&packets[0].data[56..59], [1, 2, 4]),
                _ => unreachable!(),
            }
        }
    }
    #[test]
    fn only_volatile_effects() {
        for d in [Keyboard, Base, Argb] {
            let reports = init(d);
            assert_eq!(reports.len(), 1);
            assert_eq!(&reports[0].data[6..12], [6, 15, 2, 0, 0, 8]);
        }
        assert!(init(Board).is_empty() && init(Pad).is_empty());
    }
    #[test]
    fn argb_latches_on_last_channel() {
        let colors: Vec<_> = (0..6).map(|i| vec![[i, 12, 13]; 40]).collect();
        let packets = frame(Argb, &colors).unwrap();
        assert_eq!(packets.len(), 6);
        for (i, p) in packets.iter().enumerate() {
            let c = i as u8;
            assert_eq!(p.interface, 1);
            assert!(p.feature);
            assert_eq!(p.data.len(), 321);
            assert_eq!(
                &p.data[..9],
                [0, if i == 5 { 132 } else { 4 }, c, c, 0, 40, c, 12, 13]
            );
            assert_eq!(&p.data[123..126], [c, 12, 13]);
            assert!(p.data[126..].iter().all(|&b| b == 0));
        }
    }
    #[test]
    fn z690_headers_are_padded_and_split_on_pixel_boundaries() {
        let mut colors: Vec<_> = (1..=3).map(|i| vec![[i, 12, 13]; 40]).collect();
        colors.push(vec![[4, 5, 6]]);
        let packets = frame(Board, &colors).unwrap();
        assert_eq!(packets.len(), 16);
        assert_eq!(&packets[0].data[..9], [0, 16, 0, 255, 227, 0, 0, 47, 1]);
        let mut payload = packets[0].data[9..63].to_vec();
        for p in &packets[1..] {
            assert_eq!(&p.data[..5], [0, 16, 0, 255, 228]);
            payload.extend_from_slice(&p.data[5..62]);
        }
        assert!(packets.iter().all(|p| !p.feature && p.data.len() == 65));
        assert_eq!(&payload[..6], [4, 5, 6, 1, 12, 13]);
        assert_eq!(&payload[243..246], [2, 12, 13]);
        assert_eq!(&payload[483..486], [3, 12, 13]);
        assert!(
            payload[123..243]
                .iter()
                .chain(&payload[603..])
                .all(|&b| b == 0)
        );
    }
    #[test]
    fn reject_incomplete_or_oversized_channels() {
        for d in [Keyboard, Pad, Base, Board, Argb] {
            assert!(frame(d, &[]).is_err());
            assert!(frame(d, &[vec![[0; 3]; 113]]).is_err());
        }
        let mut colors = vec![vec![[0; 3]; 40]; 6];
        colors[5].pop();
        assert!(frame(Argb, &colors).is_err());
    }
}
