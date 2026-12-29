//! Banc sans matériel. Les pilotes proposés au simulateur ne sont jamais chargés par le programme.
use super::super::super::board::{self, Monitor, Reading, raw_duty};
use super::{
    channel::{Driver, driver},
    lease::{Device, Lease, Result},
    supervise,
};
use std::cell::Cell;

const CATALOGUE: &str = include_str!("../../../../compatibility/models.txt");
const CHIPS: &str = include_str!("../../../../compatibility/chips.txt");

// Une sortie fictive par jeu de registres. Les masques excluent les autres ventilateurs.
// Le premier octet tient la consigne, les suivants le mode ou les autres points de courbe.
#[derive(Clone, Copy, PartialEq)]
enum Layout {
    Ite7,
    Ite8,
    Ite89,
    Nct,
    Bit,
    Curve,
    Fintek,
    Winbond,
    SmartFan,
}
use Layout::*;

fn layouts(chip: &str) -> &'static [Layout] {
    match chip {
        "ITE-A" | "IT8718F" | "IT8720F" | "IT8772E" => &[Ite7],
        "ITE-B" => &[Ite7, Ite8, Ite89],
        "ITE-C" => &[Ite7, Ite8],
        "IT8689E" => &[Ite89],
        "IT8613E" | "IT8620E" | "IT8625E" | "IT8628E" | "IT8665E" | "IT8686E" | "IT8688E"
        | "IT8696E" | "IT8721F" | "IT8728F" | "IT8792E" | "IT87952E" => &[Ite8],
        "W83627EHF" | "W83627DHG" => &[Winbond],
        "W83667HG" => &[SmartFan],
        "F71882" | "F71889AD" => &[Fintek],
        "NCT668x" => &[Bit],
        "NCT6687DR" => &[Curve],
        "NCT67xxD" => &[Nct, Bit],
        "NCT677xF" | "NCT6776F" | "NCT6779D" | "NCT6791D" | "NCT6793D" | "NCT6795D"
        | "NCT6796D" | "NCT6796DS" | "NCT6796DR" | "NCT6797D" | "NCT6798D" | "NCT6799D"
        | "NCT6701D" | "NCT5585D" => &[Nct],
        _ => panic!("Unknown fixture {chip}"),
    }
}
type State = [u8; 7];
struct Registers {
    layout: Layout,
    fields: &'static [(usize, u8)],
    bytes: Cell<[u8; 0xc80]>,
    writes: Cell<usize>,
}
impl Registers {
    fn new(layout: Layout) -> Self {
        let fields: &'static [(usize, u8)] = match layout {
            Ite7 => &[(0x15, 0xff), (0x13, 1)],
            Ite8 | Ite89 => &[(0x63, 0xff), (0x15, 0xff), (0x13, 1)],
            Nct => &[(0x109, 0xff), (0x102, 0x70)],
            Bit => &[(0xa29, 0xff), (0xa00, 2)],
            Curve => &[
                (0xc70, 255),
                (0xc72, 255),
                (0xc74, 255),
                (0xc76, 255),
                (0xc78, 255),
                (0xc7a, 255),
                (0xc7c, 255),
            ],
            Fintek => &[(0xa3, 0xff)],
            Winbond => &[(1, 0xff), (4, 0x0c)],
            SmartFan => &[(1, 0xff), (4, 0x0c), (0x7c, 0x10), (0x62, 0x10)],
        };
        let mut bytes = [0xa5; 0xc80];
        bytes[0x102] = 0xc3;
        bytes[0x13] = 0xfe;
        bytes[0xa01] = 0x40;
        bytes[0x7c] = 0x53;
        bytes[0x62] = 0x37;
        for i in 0..7 {
            bytes[0xc70 + 2 * i] = 55 + 27 * i as u8;
        }
        Self {
            layout,
            fields,
            bytes: Cell::new(bytes),
            writes: Cell::new(0),
        }
    }
    fn store(&self, address: usize, mask: u8, value: u8) {
        let mut b = self.bytes.get();
        b[address] = (b[address] & !mask) | (value & mask);
        self.bytes.set(b);
    }
}
impl Device<7> for Registers {
    fn read(&self) -> Result<State> {
        let mut out = [0; 7];
        let b = self.bytes.get();
        for (byte, &(addr, mask)) in out.iter_mut().zip(self.fields) {
            *byte = b[addr] & mask;
        }
        Ok(out)
    }
    fn manual(&self, pct: u8) -> State {
        let pwm = raw_duty(pct);
        let mut s = [0; 7];
        s[0] = pwm;
        match self.layout {
            Ite7 => {
                s[0] >>= 1;
                s[1] = 1;
            }
            Ite8 | Ite89 => {
                s[1] = if self.layout == Ite89 {
                    0x7f
                } else {
                    self.bytes.get()[0x15] & 0x7f
                };
                s[2] = 1;
            }
            Bit => s[1] = 2,
            Curve => s.fill(pwm),
            _ => (),
        }
        s
    }
    fn write(&self, old: State, target: State, attempted: &mut bool) -> Result<()> {
        assert_eq!(self.read()?, old);
        *attempted = true;
        self.writes.set(self.writes.get() + 1);
        if self.layout == Nct {
            // Exécuter les mêmes transitions que le pilote réel.
            let read = |r: u8| Ok(self.bytes.get()[0x100 + usize::from(r)]);
            let write = |r: u8, v| {
                self.store(0x100 + usize::from(r), 255, v);
                Ok(())
            };
            return if target[1] == 0 {
                board::set_pwm(
                    Reading {
                        mode: old[1],
                        command: old[0],
                        ..Default::default()
                    },
                    target[0],
                    read,
                    write,
                )
            } else {
                board::restore(
                    (target[1], target[0]),
                    (u16::from(old[0]) * 100).div_ceil(255) as u8,
                    read,
                    write,
                )
            };
        }
        let handshake = matches!(self.layout, Bit | Curve);
        if handshake {
            self.store(0xa01, 255, 0x80);
        }
        for (&(addr, mask), v) in self.fields.iter().zip(target) {
            self.store(addr, mask, v);
        }
        if handshake {
            self.store(0xa01, 255, 0x40);
        }
        Ok(())
    }
}

fn check_chip(layout: Layout) {
    let d = Registers::new(layout);
    let before = d.bytes.get();
    let mut worker = Lease::new(&d).unwrap();
    let mut guard = Lease::new(&d).unwrap();
    // Le transfert est effectué. La liaison disparaît avant la confirmation.
    assert!(
        worker
            .set(64, |m| if m == 64 {
                guard.receive(m)
            } else {
                Err("EOF")
            })
            .is_err()
    );
    let active = d.bytes.get();
    match layout {
        Ite7 => assert_eq!((active[0x15], active[0x13]), (81, 255)),
        Ite8 | Ite89 => assert_eq!(
            (active[0x63], active[0x15], active[0x13]),
            (163, if layout == Ite89 { 127 } else { 37 }, 255)
        ),
        Nct => assert_eq!((active[0x109], active[0x102]), (163, 0x83)),
        Bit => assert_eq!(
            (active[0xa29], active[0xa00], active[0xa01]),
            (163, 0xa7, 0x40)
        ),
        Curve => assert!(active[0xc70..=0xc7c].iter().step_by(2).all(|&v| v == 163)),
        Fintek => assert_eq!(active[0xa3], 163),
        Winbond | SmartFan => {
            assert_eq!((active[1], active[4]), (163, 0xa1));
            if layout == SmartFan {
                assert_eq!((active[0x7c], active[0x62]), (0x43, 0x27));
            }
        }
    }
    supervise(&mut guard, std::io::empty(), std::io::sink(), || true).unwrap();
    assert!(d.bytes.get() == before);
    guard.restore().unwrap();
    assert_eq!(d.writes.get(), 2);

    let mut lease = Lease::new(&d).unwrap();
    lease.set(71, |_| Ok(())).unwrap();
    let addr = d.fields.last().unwrap();
    d.store(addr.0, addr.1, !d.bytes.get()[addr.0]);
    assert!(lease.restore().is_err());
    assert_eq!(d.writes.get(), 3);
}
#[test]
fn every_board_has_a_sourced_chip_and_recovers_after_writer_loss() {
    let rows = CHIPS
        .lines()
        .filter(|r| !r.starts_with('#'))
        .map(|s| s.split_once('|').unwrap())
        .collect::<Vec<_>>();
    let boards = CATALOGUE
        .lines()
        .filter_map(|s| s.strip_prefix("board|"))
        .collect::<Vec<_>>();
    assert_eq!((rows.len(), boards.len()), (249, 249));
    let (mut paths, mut trials) = (0, 0);
    for ((model, chips), names) in rows.into_iter().zip(boards) {
        assert_eq!(names.split('|').next(), Some(model));
        let route = driver(model, 0);
        if let Some(Driver::Board(chip)) = route {
            assert!(chips.starts_with(match chip {
                Monitor::Nct6796dr => "NCT6796DR:",
                Monitor::Nct6798d => "NCT6798D:",
            }));
        }
        for item in chips.split_whitespace() {
            let (chip, source) = item.split_once(':').unwrap();
            assert!(source == "owner" || source.parse::<u16>().is_ok());
            paths += 1;
            for layout in layouts(chip) {
                check_chip(*layout);
                trials += 1;
            }
        }
    }
    assert_eq!((paths, trials), (270, 388));
}

// Cas conditionnel OverdriveN. Ces deux informations devraient provenir du pilote.
// Le régime mesuré et les paramètres annexes ne font pas partie de la cible.
struct Radeon {
    mode: Option<u8>,
    target: Cell<u16>,
    measured: u16,
    zero_rpm: bool,
}
impl Device for Radeon {
    fn read(&self) -> Result<[u8; 3]> {
        let [lo, hi] = self.target.get().to_le_bytes();
        match (self.mode, self.zero_rpm) {
            (Some(1), false) => Ok([1, lo, hi]),
            _ => Err("Fan policy unverified"),
        }
    }
    fn manual(&self, pct: u8) -> [u8; 3] {
        let [lo, hi] = (u16::from(pct) * 30).to_le_bytes();
        [1, lo, hi]
    }
    fn write(&self, expected: [u8; 3], next: [u8; 3], attempted: &mut bool) -> Result<()> {
        assert_eq!(self.read()?, expected);
        *attempted = true;
        self.target.set(u16::from_le_bytes([next[1], next[2]]));
        Ok(())
    }
}
#[test]
fn radeon_target_is_not_measured_rpm_or_proof_of_mode() {
    let mut n = 0;
    for name in CATALOGUE.lines().filter_map(|r| r.strip_prefix("gpu|AMD ")) {
        n += 1;
        assert!(driver(&format!("AMD {name}"), 0).is_none());
        let mut gpu = Radeon {
            mode: None,
            target: Cell::new(1500),
            measured: 1420,
            zero_rpm: false,
        };
        assert!(Lease::new(&gpu).is_err());
        gpu.mode = Some(1);
        let mut guard = Lease::new(&gpu).unwrap();
        let mut worker = Lease::new(&gpu).unwrap();
        worker.set(60, |m| guard.receive(m)).unwrap();
        assert_eq!(gpu.target.get(), 1800);
        supervise(&mut guard, std::io::empty(), std::io::sink(), || true).unwrap();
        assert_eq!(gpu.target.get(), 1500);
        assert_ne!(gpu.target.get(), gpu.measured);
        gpu.zero_rpm = true;
        assert!(Lease::new(&gpu).is_err());
    }
    assert_eq!(n, 16);
}

#[test]
fn nzxt_status_cannot_reconstruct_a_lost_curve() {
    let mut count = [0; 4];
    for row in CATALOGUE.lines().filter(|s| s.contains("|NZXT ")) {
        let mut parts = row.split('|').skip(1);
        let name = parts.next().unwrap();
        assert!((0..8).all(|i| driver(name, i).is_none()));
        // Deux configurations qui donnent la même télémétrie avant la prise de contrôle.
        // Après le transfert, même le rapport suivant ne peut plus les distinguer.
        match parts.next().unwrap() {
            "1E71/1711" => {
                count[0] += 1;
                for i in 0u8..6 {
                    // Un ordre GRID remplace entièrement la consigne du canal sans la renvoyer.
                    let command = [2, 0x4d, i, 0, 70];
                    let crash = |previous| {
                        let mut duties = [65; 6];
                        duties[usize::from(i)] = previous;
                        duties[usize::from(command[2])] = command[4];
                        duties
                    };
                    assert_eq!(crash(56), crash(57));
                }
            }
            "1E71/170E" => {
                count[1] += 1;
                for lost in 1..=36 {
                    let crash = |initial| {
                        let mut curve = [60; 36];
                        curve[0] = initial;
                        for duty in curve.iter_mut().take(lost) {
                            *duty = 80;
                        }
                        curve
                    };
                    assert_eq!(crash(45), crash(50));
                }
            }
            "1E71/2007" => {
                count[2] += 1;
                assert_eq!(parts.next(), Some("1E71/2014")); // X3, pompe seule.
            }
            pid @ ("1E71/3008" | "1E71/300C" | "1E71/300E" | "1E71/3012") => {
                count[3] += 1;
                let profile = |warm| {
                    let mut command = [0; 64];
                    let v = u8::from(pid != "1E71/3008");
                    command[..4].copy_from_slice(&[0x72, 2, v, v]);
                    command[4..29].fill(55);
                    command[29..43].fill(warm);
                    command[43] = 100;
                    command
                };
                let (a, b) = (profile(68), profile(79));
                assert_eq!(a[4 + 30 - 20], b[4 + 30 - 20]);
                assert_ne!(a[4 + 45 - 20], b[4 + 45 - 20]);
            }
            _ => panic!("Unknown controller {name}"),
        }
    }
    assert_eq!(count, [1, 1, 1, 4]);
}
