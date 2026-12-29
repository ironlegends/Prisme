//! Paramètres traduits vers le studio. Les préférences ne donnent aucune autorisation.
use super::*;
use crate::studio::Scene;

#[derive(Default)]
pub(crate) struct Presentation {
    pub locale: Option<String>,
    pub interval: Option<u64>,
    pub grid: Option<u16>,
    pub expanded: Option<bool>,
    pub visibility: u32,
    pub hidden: u32,
    pub favorites: Vec<Scene>,
    pub cooling: Reference,
}
#[derive(Default)]
pub(crate) struct Reference {
    pub fans: Vec<FanInfo>,
    pub curves: Vec<CurveInfo>,
}
pub(crate) struct FanInfo {
    pub configured: Option<bool>,
    pub curve: Option<usize>,
    pub sensor: Option<u16>,
    pub start: Option<f64>,
    pub stall: Option<f64>,
    pub speed_offset: Option<f64>,
    pub temp_offset: Option<f64>,
}
#[derive(Default)]
pub(crate) struct CurveInfo {
    pub points: Vec<[f32; 3]>,
    pub relative: bool,
}

pub(super) fn number(fields: &Fields, key: &str) -> Option<f64> {
    match fields.get(key)? {
        Value::Number(v) if v.is_finite() && v.abs() <= 1_000_000_000. => Some(*v),
        _ => None,
    }
}
pub(super) fn integer(
    fields: &Fields,
    key: &str,
    range: std::ops::RangeInclusive<u32>,
) -> Option<u32> {
    let n = number(fields, key)?;
    (n >= 0. && n.fract() == 0. && range.contains(&(n as u32))).then_some(n as u32)
}
pub(super) fn flag(fields: &Fields, key: &str) -> Option<bool> {
    if let Value::Flag(value) = fields.get(key)? {
        Some(*value)
    } else {
        None
    }
}
impl From<&Curve> for CurveInfo {
    fn from(c: &Curve) -> Self {
        let Some(points) = c.points.as_ref() else {
            return Self::default();
        };
        if points.len() > 256
            || points.iter().any(|p| {
                ![p.temp, p.speed, p.exponent]
                    .into_iter()
                    .all(|x| x.is_finite() && (0.0..=1000.).contains(&x))
            })
        {
            return Self::default();
        }
        let relative = points.iter().all(|p| p.temp <= 1. && p.speed <= 1.);
        Self {
            points: points
                .iter()
                .map(|p| [p.temp, p.speed, p.exponent])
                .collect(),
            relative,
        }
    }
}

impl Archive {
    pub(in crate::signal_import) fn presentation(&self) -> Presentation {
        let group = |key: &str| self.settings.get(key);
        let locale = match group("UI").and_then(|v| v.get("Locale")) {
            Some(Value::Choice(s)) if crate::i18n::locale(s).is_some() => Some(s.clone()),
            _ => None,
        };
        let interval = group(r"lighting\effectTimer")
            .and_then(|v| integer(v, "Interval", 5000..=3_600_000))
            .filter(|v| v.is_multiple_of(1000))
            .map(|ms| u64::from(ms / 1000));
        let grid = group("layouts")
            .and_then(|v| integer(v, "gridSize", 1..=100))
            .map(|n| n as u16);
        let expanded = group(r"UI\Navigation").and_then(|v| flag(v, "expanded"));
        let mut visibility = 0;
        let mut hidden = 0;
        for (index, (zone, _)) in crate::studio::ZONES.iter().enumerate() {
            let Some(link) = self.links.get(*zone) else {
                continue;
            };
            let mut views = self
                .layout_views
                .iter()
                .filter(|v| integer(v, "endpoint", 0..=511) == Some(link.endpoint as u32));
            // Les vues multiples ne permettent pas de choisir la bonne disposition.
            if let Some(value) = views.next().and_then(|v| flag(v, "hidden"))
                && views.next().is_none()
            {
                visibility |= 1 << index;
                if value {
                    hidden |= 1 << index;
                }
            }
        }
        let mut favorites = Vec::new();
        for effect in self.effects.iter().filter(|e| e.favorite == Some(true)) {
            let Some(scene) = effect.convertible() else {
                continue;
            };
            if !favorites.contains(&scene) {
                favorites.push(scene);
            }
        }
        let cooling = Reference {
            curves: self.curves.iter().map(CurveInfo::from).collect(),
            fans: self
                .fans
                .iter()
                .map(|f| {
                    let v = &f.settings;
                    FanInfo {
                        configured: flag(v, "Configured"),
                        curve: f.curve,
                        sensor: integer(v, "sensorSlot", 0..=65535).map(|n| n as u16),
                        start: number(v, "StartSpeed"),
                        stall: number(v, "StallSpeed"),
                        speed_offset: number(v, "SpeedOffset"),
                        temp_offset: number(v, "TempOffset"),
                    }
                })
                .collect(),
        };
        Presentation {
            locale,
            interval,
            grid,
            expanded,
            visibility,
            hidden,
            favorites,
            cooling,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reads_only_valid_values_and_never_starts_the_saved_playlist() {
        let mut a = Archive::default();
        a.settings.insert(
            "UI".into(),
            Fields::from([("Locale".into(), Value::Choice("fr_CA".into()))]),
        );
        a.settings.insert(
            r"lighting\effectTimer".into(),
            Fields::from([("Interval".into(), Value::Number(300000.))]),
        );
        a.settings.insert(
            "layouts".into(),
            Fields::from([("gridSize".into(), Value::Number(4.))]),
        );
        a.effects = vec![
            Effect {
                kind: Kind::Screen,
                favorite: Some(true),
                ..Default::default()
            },
            Effect {
                favorite: Some(true),
                ..Default::default()
            },
        ];
        let p = a.presentation();
        assert_eq!(p.interval, Some(300));
        assert_eq!(p.grid, Some(4));
        assert_eq!(p.locale.as_deref(), Some("fr_CA"));
        assert_eq!(p.favorites, [Scene::Screen]);
        a.settings
            .get_mut("layouts")
            .unwrap()
            .insert("gridSize".into(), Value::Number(0.));
        a.settings
            .get_mut(r"lighting\effectTimer")
            .unwrap()
            .insert("Interval".into(), Value::Number(9.99e12));
        assert!(a.presentation().grid.is_none() && a.presentation().interval.is_none());
    }
    #[test]
    fn fan_reference_keeps_relative_values_and_unconfigured_channels() {
        let mut a = Archive::default();
        a.fans.push(Fan {
            curve: Some(0),
            settings: Fields::from([
                ("Configured".into(), Value::Flag(false)),
                ("StartSpeed".into(), Value::Number(0.2)),
            ]),
        });
        a.curves.push(Curve {
            settings: Default::default(),
            points: Some(vec![Point {
                temp: 0.2,
                speed: 0.3,
                exponent: 1.5,
            }]),
        });
        let data = a.presentation().cooling;
        assert_eq!(data.fans[0].configured, Some(false));
        assert_eq!(data.fans[0].curve, Some(0));
        assert_eq!(data.fans[0].start, Some(0.2));
        assert!(data.curves[0].relative);
        assert_eq!(data.curves[0].points, [[0.2, 0.3, 1.5]]);
    }
}
