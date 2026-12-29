//! Même vocabulaire pour les lectures du registre et les copies JSON non fiables.
use super::*;

type Group<'a> = (&'a str, &'a [&'a str], &'a [&'a str], &'a [&'a str]);
pub(super) const GLOBALS: &[Group<'_>] = &[
    (
        "app",
        &[
            "StartupLaunch",
            "SteamerMode",
            "StreamerMode",
            "RestartDevicesOnWake",
            "useOpenGL",
            "autoclose_conflicts",
            "AdminLaunch",
        ],
        &[],
        &[],
    ),
    ("video", &["compatibility"], &["display", "framerate"], &[]),
    (
        "layouts",
        &["autoLayoutEnabled"],
        &["brightness", "gridSize"],
        &[],
    ),
    ("lighting", &["AutoPlaylistTimer"], &[], &[]),
    (r"lighting\effectTimer", &[], &["Interval"], &[]),
    (
        "devices",
        &[
            "canDisableWdl",
            "canDisableForegroundFocus",
            "canSetBackgroundPriority",
        ],
        &[],
        &[],
    ),
    (
        "window",
        &[
            "ExitOnClose",
            "HideToMiniPlayer",
            "maximized",
            "SilentStart",
        ],
        &[],
        &[],
    ),
    ("UI", &[], &[], &["Locale"]),
    (r"UI\ColorMenu", &[], &[], &["colorType"]),
    (r"UI\Customize", &["showLedPositions"], &["pageIndex"], &[]),
    (r"UI\Navigation", &["expanded"], &[], &[]),
    (
        "Monitoring",
        &["Disabled", "GpuEnabled", "MotherboardEnabled"],
        &[],
        &[],
    ),
    (r"Monitoring\Fans", &["Disabled"], &[], &[]),
    (
        "Macroblocks",
        &["enabled", "KeyboardHookAllowed", "MouseHookAllowed"],
        &[],
        &[],
    ),
];

const EFFECT_FLAGS: &[&str] = &[
    "reverse",
    "vertical",
    "horizontal",
    "mirror",
    "flip",
    "random_colors",
    "audio_reactive",
];
const EFFECT_NUMBERS: &[&str] = &[
    "motion_smoothing",
    "blur_amount",
    "speed",
    "angle",
    "direction",
    "scale",
    "size",
    "width",
    "height",
    "density",
    "frequency",
    "intensity",
    "opacity",
    "sensitivity",
    "hue",
    "gamma",
    "rotation",
    "duration",
    "delay",
    "zoom",
    "offset",
    "noise",
    "amplitude",
];
pub(super) const EFFECT_COLORS: &[&str] = &[
    "color1",
    "color2",
    "color3",
    "color4",
    "color5",
    "color6",
    "color7",
    "color8",
    "background_color",
    "foreground_color",
    "primary_color",
    "secondary_color",
];
// Dans l’ordre de lecture du registre : booléens, nombres, choix.
pub(super) type FieldGroup = [&'static [&'static str]; 3];
pub(super) const EFFECT: FieldGroup = [EFFECT_FLAGS, EFFECT_NUMBERS, &["picture_mode"]];
pub(super) const DEVICE: FieldGroup = [
    &["enabled", "mirror", "conflictBypass"],
    &["brightness", "framerate", "hue", "saturation"],
    &[],
];
pub(super) const ENDPOINT: FieldGroup = [
    &["enabled", "mirror"],
    &["rotation", "x", "y", "brightness", "hue", "saturation"],
    &[],
];
pub(super) const LAYOUT_VIEW: FieldGroup = [&["hidden", "expanded"], &[], &[]];
pub(super) const FAN: FieldGroup = [
    &["Configured"],
    &["SpeedOffset", "StallSpeed", "StartSpeed", "TempOffset"],
    &[],
];
pub(super) const CURVE: FieldGroup = [&[], &["curve", "min", "max", "start", "stop"], &["type"]];

fn typed(
    fields: &Fields,
    [flags, numbers, choices]: FieldGroup,
    extra: impl Fn(&str, &Value) -> bool,
) -> bool {
    fields.iter().all(|(k, v)| {
        let key = k.as_str();
        match v {
            Value::Flag(_) if flags.contains(&key) => true,
            Value::Number(n) if numbers.contains(&key) => n.is_finite(),
            Value::Choice(s) if choices.contains(&key) => registry::choice(key, s).is_some(),
            _ => extra(key, v),
        }
    })
}

fn index(v: &Value, len: usize) -> bool {
    matches!(v, Value::Number(n) if n.fract()==0. && *n>=0. && *n < len as f64)
}

fn known_field(name: &str) -> bool {
    GLOBALS
        .iter()
        .map(|&(_, flags, numbers, choices)| [flags, numbers, choices])
        .chain([EFFECT, DEVICE, ENDPOINT, LAYOUT_VIEW, FAN, CURVE])
        .flatten()
        .any(|group| group.contains(&name))
        || EFFECT_COLORS.contains(&name)
        || name
            .strip_prefix("Channel ")
            .and_then(|n| n.parse::<u8>().ok())
            .is_some_and(|n| (1..=32).contains(&n))
        || matches!(
            name,
            "lastTab"
                | "consoleOpen"
                | "trayIcon"
                | "scale"
                | "points"
                | "fanCurve"
                | "tempSensor"
                | "geometry"
                | "recentColors"
                | "isFavorite"
                | "color"
                | "contrast"
                | "boost"
        )
}

impl Archive {
    pub(super) fn fields_valid(&self) -> bool {
        let no_more = |_: &str, _: &Value| false;
        self.settings.iter().all(|(path, settings)| {
            if path == r"lighting\endpoint" {
                return typed(settings, [&[], &["scaleX", "scaleY"], &[]], no_more);
            }
            let Some(&(_, flags, numbers, choices)) = GLOBALS.iter().find(|(p, ..)| *p == path)
            else {
                return false;
            };
            typed(settings, [flags, numbers, choices], |k, v| {
                match (path.as_str(), k, v) {
                    ("window", "geometry", Value::Rect(_)) => true,
                    (r"UI\ColorMenu", name, Value::Color(_)) => name
                        .strip_prefix("recentColor")
                        .and_then(|n| n.parse::<u8>().ok())
                        .is_some_and(|n| n < 128),
                    _ => false,
                }
            })
        }) && self.effects.iter().all(|e| {
            typed(&e.settings, EFFECT, |k, v| {
                EFFECT_COLORS.contains(&k) && matches!(v, Value::Color(_))
            })
        }) && self.devices.iter().all(|d| {
            typed(&d.settings, DEVICE, |k, v| match k {
                "endpoint" => index(v, self.endpoints.len()),
                "battery.trayIcon" => matches!(v, Value::Flag(_)),
                _ => false,
            })
        }) && self.endpoints.iter().all(|f| {
            typed(f, ENDPOINT, |k, v| {
                matches!(k, "position.x" | "position.y" | "scaleX" | "scaleY")
                    && matches!(v, Value::Number(_))
            })
        }) && self.device_views.iter().all(|f| {
            typed(f, [&["consoleOpen"], &[], &["lastTab"]], |k, v| match k {
                "device" => index(v, self.devices.len()),
                "anonymousTab" => index(v, self.device_views.len()),
                _ => false,
            })
        }) && self.layout_views.iter().all(|f| {
            typed(f, LAYOUT_VIEW, |k, v| {
                k == "endpoint" && index(v, self.endpoints.len())
            })
        }) && self.fans.iter().all(|f| {
            typed(&f.settings, FAN, |k, v| {
                k == "sensorSlot" && matches!(v, Value::Number(n) if n.is_finite())
            })
        }) && self
            .curves
            .iter()
            .all(|c| typed(&c.settings, CURVE, no_more))
            && self.skipped.keys().all(|k| known_field(k))
    }
}
