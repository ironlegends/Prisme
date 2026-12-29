//! Liste et commandes de Disposition. Masquer un élément ne modifie jamais le profil.
use super::*;

struct Device {
    name: &'static str,
    art: usize,
    zones: &'static [usize],
}
impl Device {
    const fn new(name: &'static str, art: usize, zones: &'static [usize]) -> Self {
        Self { name, art, zones }
    }

    fn mask(&self) -> u32 {
        self.zones.iter().fold(0, |mask, i| mask | (1 << i))
    }
}
const DEVICES: [Device; 8] = [
    Device::new("BlackWidow V4 X", 0, &[0]),
    Device::new("Goliathus Extended", 1, &[1]),
    Device::new("Base Station Chroma", 2, &[2]),
    Device::new("Chroma ARGB", 3, &[3, 4, 5, 6, 7, 8]),
    Device::new("ASRock Z690-C/ac", 4, &[9, 10, 11, 12]),
    Device::new("Corsair Vengeance Pro", 7, &[13, 14]),
    Device::new("EVGA RTX 3080", 8, &[15]),
    Device::new("Govee", 5, &[16]),
];
pub(super) const PC: u32 = (1 << 16) - 1;
pub(super) fn visible(d: &Desk) -> u32 {
    let layer = if d.key() == "govee" {
        1 << 16
    } else if d.studio.solo {
        1 << d.zone
    } else {
        PC
    };
    layer & !d.studio.hidden
}
pub(super) fn shown(d: &Desk, v: &View) -> Vec<Shape> {
    let mask = visible(d);
    let rope = d.key() == "govee";
    shapes(d, v)
        .filter(|s| mask & (1 << if rope { 16 } else { s.zone }) != 0)
        .collect()
}
pub(super) fn select(d: &mut Desk, index: usize) {
    d.zone = index;
    d.studio.deselected = false;
    d.studio.point = 0;
    d.studio.group = Default::default();
    d.studio.hidden &= !(1 << index);
}
fn show(d: &mut Desk, mask: u32) {
    d.studio.hidden = !mask & PC;
    d.studio.deselected = mask == 0;
    d.studio.solo = false;
    d.studio.group = Default::default();
    if mask != 0 && (mask & (1 << d.zone)) == 0 {
        select(d, mask.trailing_zeros() as usize);
    }
}
pub(super) fn deselect(d: &mut Desk) {
    d.studio.deselected = true;
    d.studio.sources = false;
    d.studio.group = Default::default();
}
fn choose_zone(d: &mut Desk, i: usize) {
    let mask = visible(d);
    // Govee segments and PC channels use separate coordinate spaces.
    let ctrl = unsafe { GetKeyState(VK_CONTROL as i32) } < 0;
    if d.zone != 16 && i != 16 && mask != 0 && !d.studio.deselected && ctrl {
        let previous = selected_set(d);
        show(d, mask | (1 << i));
        d.studio.group = previous;
        extend(d, i);
    } else {
        select(d, i);
    }
}
fn expanded(d: &Desk) -> &'static [usize] {
    d.studio
        .expanded_device
        .and_then(|i| DEVICES.get(i))
        .filter(|dev| dev.zones.len() > 1)
        .map_or(&[], |dev| dev.zones)
}

fn expanded_zone(d: &Desk, id: u32) -> Option<usize> {
    let zone = ((id - 6400) % 20) as usize;
    expanded(d).contains(&zone).then_some(zone)
}

fn device_row(zone: usize) -> Option<usize> {
    DEVICES.iter().position(|dev| dev.zones.contains(&zone))
}

pub(super) fn channels(zone: usize) -> &'static [usize] {
    device_row(zone).map_or(&[], |i| DEVICES[i].zones)
}

// Dix identifiants Win32 historiques, centrés sur la page du segment choisi.
pub(super) fn first_tab(d: &Desk) -> usize {
    d.segment / 10 * 10
}

/// Highlight only the visible drawing. Never change the selection, group or device.
pub(super) fn linked_zone(d: &Desk, id: u32) -> Option<usize> {
    let mask = visible(d);
    if d.zone == 16 {
        return (mask != 0 && (463..=472).contains(&id))
            .then(|| first_tab(d) + (id - 463) as usize);
    }
    let zone = match id {
        940..=946 | 950..=956 => match DEVICES[((id - 940) % 10) as usize].zones {
            &[zone] => zone,
            zones if zones.contains(&d.zone) => d.zone,
            _ => return None,
        },
        6403..=6414 | 6423..=6434 => expanded_zone(d, id)?,
        _ => return None,
    };
    (mask & (1 << zone) != 0).then_some(zone)
}

fn preview_id(d: &Desk) -> Option<u32> {
    let zone = d.studio.layout_hover?;
    let mask = visible(d);
    if d.zone == 16 {
        let index = zone.checked_sub(first_tab(d))?;
        return (index < 10 && mask != 0).then(|| 463 + index as u32);
    }
    if zone >= 16 || mask & (1 << zone) == 0 {
        return None;
    }
    Some(if expanded(d).contains(&zone) {
        6400 + zone as u32
    } else {
        940 + device_row(zone)? as u32
    })
}

pub(super) fn click(_hwnd: HWND, d: &mut Desk, id: u32) {
    let mask = visible(d);
    match id {
        932 | 957 if d.key() == "govee" => {
            d.studio.hidden ^= 1 << 16;
            d.studio.deselected = visible(d) == 0;
            d.studio.group = Default::default();
        }
        932 => show(d, if mask == PC { 0 } else { PC }),
        933 => {
            d.studio.sources = false;
            d.studio.tones = !d.studio.tones;
        }
        934 => deselect(d),
        935 if !d.studio.deselected && mask != 0 => {
            if d.zone == 16 {
                d.studio.hidden |= 1 << 16;
            } else {
                show(d, mask & !selected_set(d).pc());
            }
            deselect(d);
            d.note = "Sélection masquée sur le canevas. Utilise l’œil pour la réafficher.".into();
        }
        940..=947 => {
            let i = (id - 940) as usize;
            let dev = &DEVICES[i];
            if dev.zones.len() > 1 {
                d.studio.expanded_device = (d.studio.expanded_device != Some(i)).then_some(i);
            } else {
                choose_zone(d, dev.zones[0]);
            }
        }
        6403..=6414 | 6423..=6434 => {
            let Some(zone) = expanded_zone(d, id) else {
                return;
            };
            if id < 6420 {
                choose_zone(d, zone)
            } else {
                show(d, (mask & PC) ^ (1 << zone));
            }
        }
        957 => select(d, 16),
        950..=956 => {
            let bits = DEVICES[(id - 950) as usize].mask();
            let visible = mask & PC;
            let next = if visible & bits == 0 {
                visible | bits
            } else {
                visible & !bits
            };
            show(d, next);
        }
        _ => {}
    }
}
fn visibility(s: &mut Sheet, id: u32, a: Area, name: &str, on: bool) {
    let (action, icon) = if on {
        ("Masquer", "\u{E7B3}")
    } else {
        ("Afficher", "\u{ED1A}")
    };
    s.ico(id, a, &format!("{action} {name} sur le canevas"), icon);
}

fn list(s: &mut Sheet, d: &Desk, v: &View, area: Area) {
    if let Some(e) = &d.studio.plans {
        return plans::page(s, area, e);
    }
    let [x, y, w, h] = area;
    let rope = d.zone == 16;
    let shown = visible(d);
    s.link(479, [x, y, w - 138, 32], "Mes dispositions", "\u{E8DA}")
        .explain("Enregistrer ou charger un placement  ·  Ctrl+S");
    s.btn(5220, [x + w - 132, y, 92, 32], "Sources")
        .explain("Écran par zone");
    let restore = [x + w - 34, y, 34, 32];
    s.ico(75, restore, "Rétablir la disposition importée", "\u{E72C}");
    let choice = if d.studio.deselected {
        "Choisir un appareil"
    } else {
        d.selection()
    };
    s.combo(440, [x, y + 38, w, 33], "Appareil et zone", choice);
    let (msg, all) = if rope {
        ("Segments Govee", shown != 0)
    } else {
        ("Appareils du PC", shown == PC)
    };
    s.hint([x, y + 75, w - 146, 34], msg);
    let (action, glyph) = if all {
        ("Tout masquer", "\u{ED1A}")
    } else {
        ("Tout afficher", "\u{E7B3}")
    };
    let button = [x + w - 144, y + 75, 144, 34];
    s.link(932, button, action, glyph)
        .explain("Modifier la visibilité sur le canevas. L’éclairage reste inchangé.");
    let expanded = expanded(d);
    let rows = expanded.len().div_ceil(2) as i32;
    let pitch = ((h - 114) / (DEVICES.len() as i32 + rows)).min(79);
    let height = pitch - if pitch < 45 { 2 } else { 5 };
    let mut at = y + 114;
    for (i, dev) in DEVICES.iter().enumerate() {
        let open = expanded == dev.zones;
        let mask = dev.mask();
        let on = shown & mask != 0;
        let focused = !d.studio.deselected && dev.zones.contains(&d.zone);
        let in_group = (!rope && d.studio.group.pc() & mask != 0) || focused;
        let zones = dev.zones.len();
        let sub = match dev.zones {
            [16] => lamp_detail(v),
            &[zone] => format!("{} LED", paint::count(ZONES[zone].0)),
            _ if focused => ZONES[d.zone].1.to_string(),
            _ => format!("{zones} zones"),
        };
        s.bg = if in_group { BOX } else { PANEL };
        s.marks.push(Mark::Block([x, at, w, height], s.bg, 8));
        let card = Kind::Hardware(dev.art, sub, in_group, (zones > 1).then_some(open));
        let row = [x + 2, at + 1, w - 41, height - 2];
        s.add(940 + i as u32, row, dev.name, card)
            .explain(state_label(
                zones > 1,
                "Choisir une zone de cet appareil",
                "Sélectionner sur le canevas",
            ));
        let eye = [x + w - 39, at + 2, 36, height - 4];
        visibility(s, 950 + i as u32, eye, dev.name, on);
        s.bg = BG;
        at += pitch;
        if open {
            for (j, &zone) in dev.zones.iter().enumerate() {
                let row = [x + 10, at + (j / 2) as i32 * pitch, w - 10, height];
                let [xx, yy, ww, hh] = parts(row, 2, j as i32 % 2, 6);
                let name = ZONES[zone].1;
                let short = match zone {
                    3..=8 => format!("ARGB {}", zone - 2),
                    _ => name.rsplit_once(" · ").map_or(name, |p| p.1).to_string(),
                };
                let selected = !rope && selected_set(d).contains(zone);
                let on = shown & (1 << zone) != 0;
                s.tab(6400 + zone as u32, [xx, yy, ww - 35, hh], short, selected)
                    .explain(zone_label(v, ZONES[zone]));
                visibility(s, 6420 + zone as u32, [xx + ww - 34, yy, 34, hh], name, on);
            }
            at += pitch * rows;
        }
    }
}
fn number(s: &mut Sheet, id: u32, [x, y, w, h]: Area, name: &str, value: Value, enabled: bool) {
    let width = if name.len() == 1 {
        w - 22
    } else {
        (w / 2 - 7).clamp(55, 76)
    };
    s.hint([x, y, w - width - 3, h], name);
    s.number(id, [x + w - width, y, width, h], name, value)
        .explain("Cliquer pour saisir une valeur, ou utiliser la molette et les flèches.")
        .when(
            enabled,
            "Sélectionne une zone visible et disponible dans le profil.",
        );
}
pub fn placement(s: &mut Sheet, d: &Desk, v: &View) {
    let (left, right) = s.workspace();
    let right = shell::tabs(s, right);
    let inspect = !d.studio.deselected && d.studio.plans.is_none();
    match (inspect, d.studio.sources, d.studio.tones) {
        (true, true, _) => sources::panel(s, d, v, right),
        (true, _, true) => balance::panel(s, d, v, right),
        _ => list(s, d, v, right),
    }
    let [x, y, w, h] = left;
    let rope = d.key() == "govee";
    let n = selected_set(d).count_ones();
    let grouped = n > 1;
    let tabs = segments(v).saturating_sub(first_tab(d)).min(10);
    let rope_height = 40 * i32::from(rope && segments(v) > 1);
    let group_height = 40 * i32::from(grouped);
    let tail = 158 + rope_height + group_height;
    let a = canvas([x, y, w, h - tail]);
    s.art(a, Surface::Placement);
    let y = y + h - tail + 6;
    let shape = shown(d, v).into_iter().find(|s| s.zone == selected(d));
    let enabled = shape.is_some() && !d.studio.deselected;
    let info = if d.studio.deselected {
        "Aucune sélection".to_string()
    } else if rope {
        format!("Govee  ·  Segment {}", d.segment + 1)
    } else if grouped {
        format!("{n} zones  ·  {}", d.selection())
    } else {
        d.selection().into()
    };
    let size = if w < 620 { 19 } else { 23 };
    s.text([x, y, w - 292, 36], info, size, 650, INK);
    let action = |right, width| [x + w - right, y, width, 34];
    s.link(423, action(284, 98), "Peindre", "\u{E790}")
        .explain("Peindre les LED de cette zone")
        .when(enabled, "Affiche un appareil pour le peindre.");
    let (title, icon, help) = if d.studio.tones {
        ("Disposition", "\u{E8A9}", "Revenir aux positions")
    } else {
        ("Étalonnage", "\u{E771}", "Régler les couleurs de la zone")
    };
    s.link(933, action(180, 138), title, icon)
        .explain(help)
        .when(enabled, "Sélectionne une zone visible.");
    s.ico(74, action(36, 36), "Rétablir la zone d’origine", "\u{E777}")
        .when(enabled, "Sélectionne une zone visible.");
    let y = y + 40;
    if rope_height > 0 {
        let active = current_zone(d);
        for i in 0..tabs {
            let cell = parts([x, y, w, 32], tabs as i32, i as i32, 5);
            let segment = first_tab(d) + i;
            let title = (segment + 1).to_string();
            s.tab(463 + i as u32, cell, title, active == segment);
        }
    }
    if let Some(id) = preview_id(d)
        && let Some(control) = s.controls.iter_mut().find(|c| c.id == id)
    {
        control.linked = true;
    }
    let y = y + rope_height;
    if grouped {
        let r = [x, y, w, 32];
        s.btn(429, parts(r, 3, 0, 8), format!("Dégrouper  ·  {n}"));
        s.combo(890, parts(r, 3, 1, 8), "Sélection", "Aligner");
        s.combo(891, parts(r, 3, 2, 8), "Sélection", "Répartir");
    }
    let y = y + group_height;
    let tool = |offset, width| [x + offset, y, width, 32];
    let off = if rope {
        let segment = format!("Segment {} / {}", d.segment + 1, segments(v));
        s.combo(441, tool(0, 157), "Segment", segment)
            .when(segments(v) > 1, "Unie");
        168
    } else {
        s.toggle(450, tool(0, 100), "Isoler", d.studio.solo)
            .explain("Afficher uniquement l’appareil sélectionné.");
        s.toggle(449, tool(110, 112), "Aimant", d.studio.snap)
            .explain("Aligner les déplacements sur les intersections de la grille.");
        232
    };
    s.toggle(448, tool(off, 102), "Grille", d.studio.grid);
    if !rope {
        let mirror = state_label(
            d.look.mirrored.contains(d.key()),
            "Désactiver le miroir horizontal",
            "Miroir horizontal",
        );
        s.ico(427, tool(off + 111, 35), mirror, "\u{E8AB}")
            .when(enabled, "Sélectionne une zone.");
    }
    if !grouped {
        s.quiet(428, tool(w - 158, 158), "Tout sélectionner")
            .explain("Ctrl+A pour tout sélectionner. Ctrl+clic pour grouper.");
    }
    properties(s, d, [x, y + 40, w, 32], shape, enabled);
}

fn properties(s: &mut Sheet, d: &Desk, row: Area, shape: Option<Shape>, enabled: bool) {
    let [x, y, w, h] = row;
    let tone = d.look.calibration.get(d.key()).copied().unwrap_or_default();
    let brightness = (447, "Luminosité", pct(tone.brightness));
    if d.studio.tones && enabled {
        let cols = if w >= 768 { 3 } else { 2 };
        let cell = |i| parts([x, y + i / cols * 38, w, h], cols, i % cols, 12);
        let hue = Value::new(tone.hue.into(), -180, 180, "°");
        let saturation = Value::new(tone.saturation.into(), 0, 200, " %");
        s.sliders(
            cell,
            [
                (445, "Teinte", hue),
                (446, "Saturation", saturation),
                brightness,
            ],
        );
        return;
    }
    let rope = d.key() == "govee";
    let m = shape.unwrap_or_default();
    let [x_pos, y_pos, width, height] = if rope {
        let [width, height] = cells(m.size);
        let [x, y] = cells([m.center[0] - m.size[0] / 2., m.center[1] - m.size[1] / 2.]);
        [x, y, width.max(1), height.max(1)]
    } else {
        [m.center[0], m.center[1], m.size[0], m.size[1]].map(|n| n.round() as i32)
    };
    let (max_x, max_y, max_w, max_h, horizontal, vertical) = if rope {
        (12 - width, 9 - height, 12, 9, "Colonnes", "Lignes")
    } else {
        (320, 200, 640, 400, "Largeur", "Hauteur")
    };
    let angle = m.angle.round().rem_euclid(360.) as i32;
    let group = (w.min(650) - 116) / 2;
    let columns = [(0, 86), (106, group - 20), (106 + group, group - 4)];
    let fields = [
        (930, "X", Value::new(x_pos, 0, max_x, "")),
        (931, "Y", Value::new(y_pos, 0, max_y, "")),
        (443, horizontal, Value::new(width, 1, max_w, "")),
        (444, vertical, Value::new(height, 1, max_h, "")),
        (442, "Rotation", Value::new(angle, 0, 359, "°")),
        brightness,
    ];
    for (i, (id, name, value)) in fields.into_iter().enumerate() {
        if rope && id == 442 {
            continue;
        }
        let (offset, width) = columns[i / 2];
        let cell = [x + offset, y + (i % 2) as i32 * 38, width, h];
        number(s, id, cell, name, value, enabled);
    }
    if w > 840 {
        s.meta([x + 678, y, w - 678, h], "Ctrl + clic pour grouper");
        s.meta([x + 678, y + 38, w - 678, h], "Flèches pour déplacer");
    }
}
