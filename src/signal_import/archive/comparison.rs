//! Comparaison locale. Seuls les compteurs sont sérialisables.
use super::*;
use crate::{
    profile::{Profile, Zone},
    studio::{Look, Scene, Tint, ZONES},
};
use presentation::{Presentation, flag, integer, number};

#[derive(Default, Serialize)]
pub struct Counts {
    exact: usize,
    approximate: usize,
    reference: usize,
    missing: usize,
}

impl Counts {
    pub(crate) fn add(&mut self, status: Fidelity) {
        match status {
            Fidelity::Exact => self.exact += 1,
            Fidelity::Approximate => self.approximate += 1,
            Fidelity::Reference => self.reference += 1,
            Fidelity::Missing => self.missing += 1,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Fidelity {
    Exact,
    Approximate,
    Reference,
    Missing,
}
use Fidelity::*;

pub(crate) struct Before<'a> {
    pub look: &'a Look,
    pub profile: Option<&'a Profile>,
    pub live: Option<&'a Profile>,
    pub interval: u64,
    pub grid: Option<u16>,
    pub expanded: bool,
    pub hidden: u32,
    pub favorites: &'a [Scene],
    pub after_favorites: &'a [Scene],
}

impl crate::signal_import::Snapshot {
    pub(crate) fn imported_favorites(&self) -> Vec<Scene> {
        self.archive.presentation().favorites
    }
}

#[derive(Debug, PartialEq)]
pub(crate) struct Setting {
    pub group: &'static str,
    pub scope: String,
    pub name: String,
    pub before: Option<String>,
    pub source: Option<String>,
    pub after: Option<String>,
    pub fidelity: Fidelity,
}

impl Setting {
    pub fn changed(&self) -> bool {
        self.before.is_some() && self.before != self.after
    }
}

fn yes(value: bool) -> String {
    if value { "Oui" } else { "Non" }.into()
}
fn rgb([r, g, b]: [u8; 3]) -> String {
    format!("#{r:02X}{g:02X}{b:02X}")
}
fn num<T: ToString>(value: T) -> String {
    value.to_string()
}

impl Value {
    fn cell(&self) -> String {
        match self {
            Value::Flag(b) => yes(*b),
            Value::Number(n) if n.abs() > 1.0e9 || *n != 0. && n.abs() < 1.0e-6 => {
                format!("{n:.4e}")
            }
            Value::Number(n) => num(n),
            Value::Color(c) => rgb(*c),
            Value::Choice(s) => s.clone(),
            Value::Rect([x, y, w, h]) => format!("{x}, {y} · {w}×{h}"),
        }
    }
}

#[derive(Default)]
struct Rows(Vec<Setting>);
impl Rows {
    fn push(
        &mut self,
        group: &'static str,
        scope: &str,
        name: &str,
        values: [Option<String>; 3],
        status: Fidelity,
    ) {
        let [before, source, after] = values;
        let fidelity = if source.is_none() {
            Missing
        } else if after.is_none() && status != Missing {
            Reference
        } else if status == Exact && source != after {
            Approximate
        } else {
            status
        };
        self.0.push(Setting {
            group,
            scope: scope.into(),
            name: name.into(),
            before,
            source,
            after,
            fidelity,
        });
    }
    fn reference(&mut self, scope: &str, key: &str, value: String) {
        self.push(
            "Référence",
            scope,
            key,
            [None, Some(value), None],
            Reference,
        );
    }
    fn corrections(&mut self, scope: &str, e: &Effect) {
        for (key, n) in ["brightness", "saturation", "contrast", "boost"]
            .into_iter()
            .zip(e.corrections)
        {
            if let Some(v) = n {
                self.reference(scope, key, num(v));
            }
        }
    }

    fn fields(&mut self, scope: &str, fields: &Fields, skip: &[&str]) {
        for (name, value) in fields {
            if !skip.contains(&name.as_str()) {
                self.reference(scope, name, value.cell());
            }
        }
    }
}

impl Archive {
    pub(in crate::signal_import) fn compare(
        &self,
        profile: &Profile,
        look: &Look,
        before: Option<&Before<'_>>,
        p: &Presentation,
    ) -> Vec<Setting> {
        let mut rows = Rows::default();
        let old = before.and_then(|b| b.profile);
        let source = |path: &str, key: &str| self.settings.get(path)?.get(key).map(Value::cell);
        let mut global = |name: &str, path: &str, key: &str, was, now| {
            rows.push("Général", "", name, [was, source(path, key), now], Exact);
        };
        global(
            "Moniteur",
            "video",
            "display",
            old.map(|v| num(v.display)),
            look.display.map(num),
        );
        global(
            "Cadence",
            "video",
            "framerate",
            old.map(|v| num(v.fps.min(60))),
            look.fps.map(num),
        );
        global(
            "Luminosité générale",
            "layouts",
            "brightness",
            old.map(|v| num(v.brightness)),
            Some(num(profile.brightness)),
        );
        global(
            "Grille de placement",
            "layouts",
            "gridSize",
            before.and_then(|b| b.grid).map(num),
            p.grid.map(num),
        );
        global(
            "Barre latérale",
            r"UI\Navigation",
            "expanded",
            before.map(|b| yes(b.expanded)),
            Some(yes(p.expanded.unwrap_or(true))),
        );
        let interval = p
            .interval
            .map(|s| format!("{s} s"))
            .or_else(|| source(r"lighting\effectTimer", "Interval").map(|v| format!("{v} ms")));
        rows.push(
            "Général",
            "",
            "Intervalle de lecture",
            [
                before.map(|b| format!("{} s", b.interval)),
                interval,
                Some(format!("{} s", p.interval.unwrap_or(30))),
            ],
            if p.interval.is_some() {
                Exact
            } else {
                Reference
            },
        );
        let favorites = before.map_or(p.favorites.as_slice(), |b| b.after_favorites);
        self.compare_effects(&mut rows, look, before, favorites);
        self.compare_devices(&mut rows, profile, look, p, before);
        self.references(&mut rows);
        rows.0
    }

    fn compare_effects(
        &self,
        rows: &mut Rows,
        look: &Look,
        before: Option<&Before<'_>>,
        favorites: &[Scene],
    ) {
        let old = before.map(|b| b.look);
        let selected = self.selected();
        let scene = selected.and_then(Effect::convertible);
        rows.push(
            "Général",
            "",
            "Effet",
            [
                old.map(|v| v.scene.name().into()),
                selected.map(|e| match e.kind {
                    Kind::SideToSide => "Side To Side".into(),
                    _ => e
                        .kind
                        .scene()
                        .map_or("absent ou incompatible", Scene::name)
                        .into(),
                }),
                Some(look.scene.name().into()),
            ],
            match scene {
                Some(Scene::Screen | Scene::Solid) => Exact,
                None => Missing,
                _ => Approximate,
            },
        );
        let p = before.and_then(|b| b.profile);
        let screen = self.screen();
        for (name, key, was, now, max) in [
            (
                "Lissage",
                "motion_smoothing",
                p.map(|v| v.smoothing),
                look.smoothing,
                100,
            ),
            ("Flou", "blur_amount", p.map(|v| v.blur), look.blur, 20),
        ] {
            let source = screen.and_then(|e| e.settings.get(key)).map(Value::cell);
            let status = if screen.is_some_and(|e| integer(&e.settings, key, 0..=max).is_some()) {
                Exact
            } else {
                Reference
            };
            rows.push(
                "Effet",
                "Ambiance écran",
                name,
                [was.map(num), source, now.map(num)],
                status,
            );
        }
        for (i, e) in self.effects.iter().enumerate() {
            let scope = format!(
                "{} · {}",
                e.kind.scene().map_or("Effet", Scene::name),
                i + 1
            );
            if let Some(fav) = e.favorite {
                if let Some(s) = e.convertible() {
                    let was = before.map(|b| yes(b.favorites.contains(&s)));
                    let now = favorites.contains(&s);
                    rows.push(
                        "Effet",
                        &scope,
                        "Favori",
                        [was, Some(yes(fav)), Some(yes(now))],
                        Exact,
                    );
                } else {
                    rows.reference(&scope, "Favori", yes(fav));
                }
            }
            if e.previous {
                rows.reference(&scope, "Effet précédent", yes(true));
            }
            if !e.selected || scene.is_none() {
                rows.fields(&scope, &e.settings, &[]);
                if let Some(c) = e.color {
                    rows.reference(&scope, "Couleur", rgb(c));
                }
                rows.corrections(&scope, e);
                continue;
            }
            let values =
                |read: fn(&Look) -> String, source| [old.map(read), source, Some(read(look))];
            let mut field = |name: &str, key: &str, read: fn(&Look) -> String, status| {
                let valid = match key {
                    "intensity" | "speed" => e.percent(key).is_some(),
                    "gamma" => number(&e.settings, key)
                        .and_then(conversion::gamma)
                        .is_some(),
                    "hue" => number(&e.settings, key).and_then(conversion::hue).is_some(),
                    _ => true,
                };
                let source = e.settings.get(key).map(Value::cell);
                rows.push(
                    "Effet",
                    &scope,
                    name,
                    values(read, source),
                    if valid { status } else { Reference },
                );
            };
            field("Intensité", "intensity", |l| num(l.level), Exact);
            if e.kind == Kind::Screen {
                field(
                    "Miroir horizontal",
                    "mirror",
                    |l| yes(l.grade.mirror),
                    Exact,
                );
                field("Miroir vertical", "flip", |l| yes(l.grade.flip), Exact);
                field("Gamma", "gamma", |l| num(l.grade.gamma), Approximate);
                field("Teinte", "hue", |l| num(l.grade.tint.hue), Approximate);
                let mode = e.settings.get("picture_mode");
                let hd = matches!(mode, Some(Value::Choice(v)) if v.eq_ignore_ascii_case("HD"));
                rows.push(
                    "Effet",
                    &scope,
                    "Rendu",
                    [None, mode.map(Value::cell), Some("HD".into())],
                    if hd { Exact } else { Reference },
                );
                let mut correction =
                    |name: &str, read: fn(&Look) -> String, source: Option<i16>| {
                        rows.push(
                            "Effet",
                            &scope,
                            name,
                            values(read, source.map(num)),
                            Approximate,
                        );
                    };
                let [exposure, saturation, contrast, boost] = e.corrections;
                correction("Exposition", |l| num(l.grade.exposure), exposure);
                correction("Saturation", |l| num(l.grade.tint.saturation), saturation);
                correction("Contraste", |l| num(l.grade.contrast), contrast);
                correction("Amplification des couleurs", |l| num(l.grade.boost), boost);
                rows.fields(
                    &scope,
                    &e.settings,
                    &[
                        "mirror",
                        "flip",
                        "hue",
                        "gamma",
                        "picture_mode",
                        "intensity",
                        "motion_smoothing",
                        "blur_amount",
                    ],
                );
                if let Some(c) = e.color {
                    rows.reference(&scope, "Couleur", rgb(c));
                }
            } else {
                let [(first_key, a), (second_key, b)] = e.palette();
                let solid = e.kind == Kind::Solid;
                let mut mapped = vec!["intensity"];
                if !solid {
                    field("Vitesse", "speed", |l| num(l.speed), Approximate);
                    let vertical = values(|l| yes(l.vertical), e.vertical().map(yes));
                    rows.push("Effet", &scope, "Verticale", vertical, Exact);
                    mapped.push("speed");
                    mapped.push(if e.settings.contains_key("vertical") {
                        "vertical"
                    } else {
                        "horizontal"
                    });
                    if matches!(e.kind, Kind::SideToSide | Kind::Gradient)
                        && let Some(reverse) = flag(&e.settings, "reverse")
                    {
                        rows.push(
                            "Effet",
                            &scope,
                            "Inverser le sens",
                            [None, Some(yes(reverse)), Some(yes(reverse))],
                            Approximate,
                        );
                        mapped.push("reverse");
                    }
                }
                if (!solid || e.color.is_none())
                    && let Some(k) = first_key
                {
                    mapped.push(k);
                    if let Some(c) = e.color {
                        rows.reference(&scope, "Couleur", rgb(c));
                    }
                }
                let first = if solid { e.color.or(a) } else { a };
                let color_a = values(|l| rgb(l.first), first.map(rgb));
                rows.push("Effet", &scope, "Couleur A", color_a, Exact);
                if !solid && b.is_some() {
                    let color_b = values(|l| rgb(l.second), b.map(rgb));
                    rows.push("Effet", &scope, "Couleur B", color_b, Exact);
                    mapped.extend(second_key);
                }
                rows.fields(&scope, &e.settings, &mapped);
                rows.corrections(&scope, e);
            }
        }
    }

    fn compare_devices(
        &self,
        rows: &mut Rows,
        profile: &Profile,
        look: &Look,
        p: &Presentation,
        before: Option<&Before<'_>>,
    ) {
        for (i, (key, model)) in ZONES.into_iter().enumerate() {
            let old = before
                .and_then(|b| b.profile)
                .and_then(|v| v.zones.get(key));
            let Some(z) = profile.zones.get(key) else {
                if let Some(previous) = old {
                    rows.push(
                        "Disposition",
                        model,
                        "Activé",
                        [Some(yes(previous.enabled)), None, None],
                        Missing,
                    );
                }
                continue;
            };
            let link = self.links.get(key);
            let endpoint = link.map(|l| &self.endpoints[l.endpoint]);
            let device = link
                .and_then(|l| l.device)
                .map(|d| &self.devices[d].settings);
            let source = |name: &str| endpoint?.get(name).map(Value::cell);
            let mut layout = |name: &str, src, read: fn(&Zone) -> f32| {
                let values = [old.map(read).map(num), src, Some(num(read(z)))];
                rows.push("Disposition", model, name, values, Exact);
            };
            let x = source("position.x").or_else(|| source("x"));
            let y = source("position.y").or_else(|| source("y"));
            layout("Position X", x, |v| v.x);
            layout("Position Y", y, |v| v.y);
            layout("Échelle X", source("scaleX"), |v| v.sx);
            layout("Échelle Y", source("scaleY"), |v| v.sy);
            layout("Rotation", source("rotation"), |v| v.degrees);
            let enabled = endpoint.and_then(|e| flag(e, "enabled"));
            let parent = device.and_then(|d| flag(d, "enabled"));
            let src = enabled
                .or(parent)
                .map(|_| yes(enabled.unwrap_or(true) && parent.unwrap_or(true)));
            rows.push(
                "Disposition",
                model,
                "Activé",
                [old.map(|v| yes(v.enabled)), src, Some(yes(z.enabled))],
                Exact,
            );
            if p.visibility & (1 << i) != 0 {
                let hidden = yes(p.hidden & (1 << i) != 0);
                rows.push(
                    "Disposition",
                    model,
                    "Masqué",
                    [
                        before.map(|b| yes(b.hidden & (1 << i) != 0)),
                        Some(hidden.clone()),
                        Some(hidden),
                    ],
                    Exact,
                );
            }
            let Some(link) = link else { continue };
            let tint = look.calibration.get(key).copied().unwrap_or_default();
            let original = before.map(|b| b.look.calibration.get(key).copied().unwrap_or_default());
            let mut calibration = |name: &str, k: &str, read: fn(Tint) -> String| {
                let was = original.map(read);
                let now = read(tint);
                let input = self.control(link, k).map(|(n, _)| num(n));
                if let Some(value) = source(k).filter(|v| Some(v) != input.as_ref()) {
                    rows.reference(model, k, value);
                }
                if input.is_some() || was.as_ref().is_some_and(|v| v != &now) {
                    rows.push("Appareils", model, name, [was, input, Some(now)], Exact);
                }
            };
            calibration("Luminosité", "brightness", |t| num(t.brightness));
            calibration("Teinte", "hue", |t| num(t.hue));
            calibration("Saturation", "saturation", |t| num(t.saturation));
            let mirror = endpoint
                .and_then(|e| flag(e, "mirror"))
                .or_else(|| flag(device?, "mirror"));
            let was_mirrored = before.map(|b| b.look.mirrored.contains(key));
            if mirror.is_some() || was_mirrored == Some(true) {
                rows.push(
                    "Appareils",
                    model,
                    "Miroir",
                    [
                        was_mirrored.map(yes),
                        mirror.map(yes),
                        Some(yes(look.mirrored.contains(key))),
                    ],
                    Exact,
                );
            }
            if let (Some(device), Some(ch)) = (link.device, link.channel) {
                let (axis, _) = self.devices[device].channels[&ch][0]
                    .wiring
                    .strip_direction();
                rows.push(
                    "Appareils",
                    model,
                    "LED",
                    [None, Some(axis.into()), Some(axis.into())],
                    Exact,
                );
            }
        }
        for (i, d) in self.devices.iter().enumerate() {
            let scope = format!("Contrôleur · {}", i + 1);
            let mut used = vec!["endpoint"];
            for link in self.links.values().filter(|l| l.device == Some(i)) {
                for key in ["brightness", "hue", "saturation"] {
                    if let Some(n) = number(&d.settings, key)
                        && self.control(link, key).is_some_and(|(v, _)| v == n)
                    {
                        used.push(key);
                    }
                }
                if !self.endpoints[link.endpoint].contains_key("mirror") {
                    used.push("mirror");
                }
                used.push("enabled");
            }
            rows.fields(&scope, &d.settings, &used);
            for (ch, parts) in &d.channels {
                if !self
                    .links
                    .values()
                    .any(|l| l.device == Some(i) && l.channel == Some(*ch))
                {
                    rows.reference(
                        &scope,
                        &format!("Channel {ch}"),
                        format!(
                            "{} LED",
                            parts.iter().map(|p| p.wiring.led_count).sum::<usize>()
                        ),
                    );
                }
            }
        }
        for (i, f) in self.endpoints.iter().enumerate() {
            if !self.links.values().any(|l| l.endpoint == i) {
                rows.fields(&format!("LED · {}", i + 1), f, &[]);
            }
        }
        for (i, v) in self.layout_views.iter().enumerate() {
            let linked = integer(v, "endpoint", 0..=511).is_some_and(|ep| {
                ZONES.iter().enumerate().any(|(index, (key, _))| {
                    p.visibility & (1 << index) != 0
                        && self
                            .links
                            .get(*key)
                            .is_some_and(|l| l.endpoint == ep as usize)
                })
            });
            let skip: &[&str] = if linked {
                &["endpoint", "hidden"]
            } else {
                &["endpoint"]
            };
            rows.fields(&format!("Disposition · {}", i + 1), v, skip);
        }
    }

    fn references(&self, rows: &mut Rows) {
        for (path, fields) in &self.settings {
            let skip: &[&str] = match path.as_str() {
                "video" => &["display", "framerate"],
                "layouts" => &["brightness", "gridSize"],
                r"UI\Navigation" => &["expanded"],
                r"lighting\effectTimer" => &["Interval"],
                _ => &[],
            };
            rows.fields(&path.replace('\\', " · "), fields, skip);
        }
        for (i, view) in self.device_views.iter().enumerate() {
            rows.fields(
                &format!("UI · {}", i + 1),
                view,
                &["device", "anonymousTab"],
            );
        }
        for (i, curve) in self.curves.iter().enumerate() {
            let scope = format!("Courbe · {}", i + 1);
            rows.fields(&scope, &curve.settings, &[]);
            if let Some(points) = &curve.points {
                rows.reference(&scope, "Points", num(points.len()));
            }
        }
        for (i, fan) in self.fans.iter().enumerate() {
            let scope = format!("Ventilateur · {}", i + 1);
            rows.fields(&scope, &fan.settings, &["sensorSlot"]);
            if let Some(curve) = fan.curve {
                rows.reference(&scope, "Courbe", num(curve + 1));
            }
        }
        let skipped = self.skipped.iter().map(|(key, &n)| (key.as_str(), n));
        for (key, count) in skipped.chain(self.foreign.iter().flat_map(Foreign::counts)) {
            rows.push(
                "Référence",
                "Champs non importés",
                key,
                [None, Some(num(count)), None],
                Missing,
            );
        }
    }
}
