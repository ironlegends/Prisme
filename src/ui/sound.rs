//! Le mode de démonstration fournit seize niveaux fictifs au même calcul que WASAPI.
//! Seule l’action explicite d’activation passe par le dialogue de consentement.
use super::*;
use crate::audio::{Channel, Envelope, Response};

const SHAPES: [&str; 6] = ["Colonnes", "Miroir", "Cascade", "Pulsar", "Onde", "Rideau"];
const PALETTES: [&str; 4] = ["Personnelle", "Spectre", "Braise", "Lagon"];
const SIGNALS: [&str; 4] = ["Rythme", "Basses", "Médiums", "Aigus"];
const CHANNELS: [(Channel, &str); 3] = [
    (Channel::Mix, "Mixage"),
    (Channel::Left, "Gauche"),
    (Channel::Right, "Droite"),
];
const PRESETS: [&str; 4] = ["Par défaut", "Basses", "Voix", "Cinéma"];

fn preset(i: usize, channel: Channel) -> ([u8; 3], Response) {
    let (gains, gate, attack_ms, release_ms) = match i {
        1 => ([160, 85, 75], 4, 10, 160),
        2 => ([65, 145, 100], 6, 35, 240),
        3 => ([125, 95, 115], 2, 100, 550),
        _ => ([100; 3], 0, 0, 0),
    };
    (
        gains,
        Response {
            gate,
            attack_ms,
            release_ms,
            channel,
        },
    )
}
fn selected(l: &Look) -> Option<usize> {
    (0..PRESETS.len())
        .find(|&i| preset(i, l.audio_response.channel) == (l.audio_gains, l.audio_response))
}

fn settings(r: Response) -> [Binding<Response>; 3] {
    [
        bind!(6102, "Seuil", r.gate, 0, 50, " %"),
        bind!(6103, "Attaque", r.attack_ms, 0, 500, " ms"),
        bind!(6104, "Relâchement", r.release_ms, 0, 2000, " ms"),
    ]
}

pub fn change(d: &mut Desk, v: &View, id: u32, n: i32) -> Result<(), String> {
    let response = &mut d.look.audio_response;
    let Some(p) = settings(*response).into_iter().find(|p| p.id == id) else {
        return Ok(());
    };
    (p.write)(response, n.clamp(p.value.lo, p.value.hi));
    if active(v) {
        actions::apply(d);
    }
    Ok(())
}

pub fn name(visual: u8) -> String {
    format!(
        "{}   ·   {}",
        SHAPES[usize::from(visual % 6)],
        PALETTES[usize::from(visual / 6)]
    )
}
fn active(v: &View) -> bool {
    v.scene == Scene::Audio && !v.paused
}
fn demo(t: f32, signal: usize) -> [f32; 16] {
    std::array::from_fn(|i| {
        let x = i as f32;
        let pulse = (0.5 + 0.5 * (t * 4.5 - x * 0.4).cos()).powi(3);
        let wave = 0.5 + 0.5 * (t * 2. + x * 1.7).sin();
        let k = match signal {
            1 => 1. - x / 15.,
            2 => 1. - ((x - 7.5) / 7.5).abs(),
            3 => x / 15.,
            _ => 1.,
        };
        (0.10 + 0.34 * pulse + 0.16 * wave) * k.powi(2)
    })
}

fn simulate(t: f32, signal: usize, response: Response) -> [f32; 16] {
    // Une courte histoire synthétique permet de reproduire le même instant
    // à toute cadence, sans mémoriser de son ni ouvrir une sortie.
    let mut envelope = Envelope::default();
    let mut levels = [0.; 16];
    let history = if response.attack_ms == 0 && response.release_ms == 0 {
        0
    } else {
        100
    };
    for step in (0..=history).rev() {
        let time = t - step as f32 * 0.05;
        let mut input = demo(time, signal);
        if response.channel != Channel::Mix {
            let pan = 0.5 + 0.5 * (time * 2.).sin();
            let k = if response.channel == Channel::Left {
                pan
            } else {
                1. - pan
            };
            input = input.map(|n| n * (2. * k).sqrt());
        }
        levels = envelope.process(response, input, 0.05);
    }
    levels
}
pub fn page(s: &mut Sheet, d: &Desk, v: &View) {
    let (left, right) = s.stage();
    let [x, y, w, h] = left;
    let l = &d.look;
    let direct = active(v);
    s.panel([x, y, w, h - 151]);
    s.title(
        [x + 18, y + 8, w - 36, 33],
        state_label(direct, "Sortie audio Windows", "Simulation locale"),
    );
    s.art([x + 14, y + 48, w - 28, h - 295], Surface::Sound);
    s.bg = PANEL;
    s.meta(
        [x + 16, y + h - 244, w - 32, 31],
        state_label(
            direct,
            "La fenêtre réduite conserve l’analyse.",
            "Aucun son n’est lu pour la simulation.",
        ),
    );
    if direct {
        s.meta(
            [x + 18, y + h - 209, w - 36, 48],
            "Analyse en direct. Le microphone n’est pas utilisé.",
        );
    } else {
        for (i, n) in SIGNALS.iter().enumerate() {
            s.tab(
                914 + i as u32,
                parts([x + 14, y + h - 202, w - 28, 36], 4, i as i32, 6),
                *n,
                d.studio.signal == i,
            )
            .explain("Prévisualiser la forme avec des niveaux simulés.");
        }
    }
    s.bg = BG;
    s.title([x, y + h - 134, w - 140, 34], "Forme du visualiseur");
    s.right([x + w - 134, y + h - 134, 130, 34], "16 bandes", 13, SOFT);
    for (i, shape) in SHAPES.iter().enumerate() {
        s.tab(
            900 + i as u32,
            parts(
                [x, y + h - 89 + (i as i32 / 3) * 46, w, 38],
                3,
                i as i32 % 3,
                8,
            ),
            *shape,
            usize::from(l.visual % 6) == i,
        );
    }
    let [x, y, w, h] = s.inspector(right, 16);
    let step = ((h - 36) / 11).min(56);
    let row = |i| [x, y + i * step, w, 35];
    let response = l.audio_response;
    let current = selected(l).map_or("Personnalisé", |i| PRESETS[i]);
    s.combo(
        6100,
        row(0),
        "Préréglage",
        format!("Préréglage   ·   {current}"),
    );
    let palette = usize::from(l.visual / 6);
    for (i, label) in PALETTES.iter().enumerate() {
        let color = [l.first, [180, 99, 251], [255, 90, 43], [36, 211, 196]][i];
        s.add(
            906 + i as u32,
            parts(row(1 + i as i32 / 2), 2, i as i32 % 2, 6),
            *label,
            Kind::Palette(color, i == palette),
        )
        .explain("Choisir la palette du visualiseur.");
    }
    s.combo(
        6101,
        [x, row(3)[1], w - 48, 35],
        "Canal",
        format!("Canal   ·   {}", CHANNELS[response.channel as usize].1),
    )
    .explain("Gauche et droite pour la stéréo. Mixage pour les autres sorties.");
    s.ico(
        913,
        [x + w - 40, row(3)[1], 40, 35],
        "Ramener les trois gains à 100 %",
        "\u{E72C}",
    );
    let [bass, mid, high] = l.audio_gains.map(|g| Value::new(g.into(), 0, 200, " %"));
    s.sliders(
        |i| row(4 + i),
        [
            (910, "Basses", bass),
            (911, "Médiums", mid),
            (912, "Aigus", high),
        ],
    );
    s.fill([x, row(7)[1] - 4, w, 1], LINE);
    let [gate, attack, release] = settings(response);
    gate.slider(s, row(7))
        .explain("Ignorer les niveaux sous ce seuil.");
    attack
        .slider(s, row(8))
        .explain("Temps de montée de la lumière.");
    release
        .slider(s, row(9))
        .explain("Temps de baisse de la lumière.");
    s.primary(
        918,
        row(10),
        state_label(direct, "Revenir à l’écran", "Activer l’audio…"),
    )
    .when(!v.paused, "Reprends l’aperçu avant d’activer l’audio.");
    s.quiet(919, row(11), "Retour à l’éclairage");
}
pub fn draw(dc: HDC, area: Area, d: &Desk, v: &View) {
    if active(v) {
        live(dc, area, v)
    } else {
        let mut buf = [[0u8; 3]; crate::engine::PIXELS];
        let levels = simulate(
            (CYCLE.get() % 120000) as f32 * 0.05,
            d.studio.signal,
            d.look.audio_response,
        );
        d.look.equalizer(levels, &mut buf);
        image(dc, area, &buf, 160, 100);
    }
}
pub fn click(hwnd: HWND, d: &mut Desk, v: &View, id: u32) -> Result<(), String> {
    let k = d.look.visual;
    match id {
        900..=905 => d.look.visual = k / 6 * 6 + (id - 900) as u8,
        906..=909 => d.look.visual = (id - 906) as u8 * 6 + k % 6,
        913 => d.look.audio_gains = [100; 3],
        6100 => {
            let Some(i) = native::menu(hwnd, id, &PRESETS, selected(&d.look)) else {
                return Ok(());
            };
            (d.look.audio_gains, d.look.audio_response) = preset(i, d.look.audio_response.channel);
        }
        6101 => {
            let r = &mut d.look.audio_response;
            let Some(channel) = native::choose_pair(hwnd, id, &CHANNELS, r.channel) else {
                return Ok(());
            };
            r.channel = channel;
        }
        914..=917 => {
            d.studio.signal = (id - 914) as usize;
            return Ok(());
        }
        918 => {
            let mut next = d.look.clone();
            next.scene = if active(v) {
                Scene::Screen
            } else {
                Scene::Audio
            };
            return actions::choose(hwnd, d, v, next, true);
        }
        _ => return Ok(()),
    }
    if active(v) {
        actions::apply(d)
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn audio_preset_and_channel_names_follow_the_editor_language() {
        let mut d = Desk::new();
        d.page = 18;
        d.look.audio_response.channel = Channel::Right;
        for (language, preset, channel) in [
            ("en", "Preset   ·   Default", "Channel   ·   Right"),
            ("fr", "Préréglage   ·   Par défaut", "Canal   ·   Droite"),
        ] {
            crate::i18n::test_language(language);
            let sheet = pages::compose(&d, &View::default(), [MIN_W, MIN_H]);
            assert_eq!(sheet.control(6100).unwrap().title, preset);
            assert_eq!(sheet.control(6101).unwrap().title, channel);
        }
    }

    #[test]
    fn audio_and_motion_controls_fit_and_keep_the_current_scene() {
        let mut d = Desk::new();
        let v = View::default();
        let scene = d.look.scene;
        for page in [18, 17] {
            d.page = page;
            for size in [[MIN_W, MIN_H], [1150, 708], [1344, 836], [1920, 1080]] {
                let sheet = pages::compose(&d, &v, size);
                for id in if page == 18 { 6100..=6104 } else { 6105..=6106 } {
                    assert!(sheet.control(id).is_some(), "missing {id}");
                }
                layout::assert_control_geometry(&sheet, 6100..=6106);
            }
        }
        d.page = 18;
        for (id, n) in [(6102, 12), (6103, 64), (6104, 630)] {
            fields::change(&mut d, &v, id, n).unwrap();
        }
        let response = d.look.audio_response;
        assert_eq!(
            (response.gate, response.attack_ms, response.release_ms),
            (12, 64, 630)
        );
        assert_eq!(d.look.scene, scene);
        assert!(d.look.valid());
    }

    #[test]
    fn audio_presets_and_fake_signal_share_the_response_without_a_device() {
        let mut look = Look::default();
        for (i, _) in PRESETS.iter().enumerate() {
            (look.audio_gains, look.audio_response) = preset(i, Channel::Right);
            assert!(look.valid());
            assert_eq!(look.audio_response.channel, Channel::Right);
            assert_eq!(selected(&look), Some(i));
        }
        look.audio_gains[0] = 2;
        assert_eq!(selected(&look), None);
        for i in 0..4 {
            let raw = demo(2., i);
            assert_eq!(simulate(2., i, Response::default()), raw);
            let side = |channel| {
                simulate(
                    2.,
                    i,
                    Response {
                        channel,
                        ..Default::default()
                    },
                )
            };
            let left = side(Channel::Left);
            let right = side(Channel::Right);
            assert_ne!(left, right);
            for j in 0..16 {
                let mixed = ((left[j] * left[j] + right[j] * right[j]) / 2.).sqrt();
                assert!((raw[j] - mixed).abs() < 0.0001);
            }
            assert_ne!(simulate(2., i, preset(3, Channel::Mix).1), raw);
        }
    }

    #[test]
    fn names_and_demo_frames_distinguish_all_visualizers_without_a_source() {
        let mut names = std::collections::HashSet::new();
        let mut samples = std::collections::HashSet::new();
        for visual in 0..24 {
            let mut look = Look::default();
            look.visual = visual;
            let mut out = vec![[0; 3]; crate::engine::PIXELS];
            look.equalizer(demo(2.5, 0), &mut out);
            assert!(names.insert(name(visual)));
            assert!(samples.insert(out));
        }
        for t in 0..12 {
            for i in 0..4 {
                assert!(demo(t as f32, i).iter().all(|n| (0.0..=1.).contains(n)))
            }
        }
    }
}
