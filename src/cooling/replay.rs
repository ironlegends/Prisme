//! Rejeu local de graphes V289 en pourcentage. Pas de sonde ni d'actionneur.
//! Chaque pas consomme uniquement la température et le régime du pas précédent.
#[cfg(any(test, prisme_cooling))]
pub(crate) mod direct;
use super::{ROOT, archive, graph, profile_parts, saved_tach, transfer};
use serde::Deserialize;
use serde_json::{Value, json};
use std::io::Read;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Replay {
    profile: Value,
    control: String,
    tach: String,
    source: String,
    initial_percent: f64,
    samples: Vec<Sample>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Sample {
    at_ms: u64,
    temperature_c: u8,
    rpm: f64,
}

struct Curve {
    points: Vec<[f32; 2]>,
    up: Direction,
    down: Direction,
    ignore_limits: bool,
    start: f64,
    stop: f64,
    lpc: bool,
}

struct Direction {
    band: u8,
    delay: u8,
    step: f64,
    ticks: u8,
}

impl Direction {
    fn ready(&mut self, reached: bool) -> bool {
        self.ticks = if reached {
            self.ticks.saturating_add(1)
        } else {
            0
        };
        if reached && self.ticks >= self.delay {
            self.ticks = 0;
            return true;
        }
        false
    }
}

impl Replay {
    fn curve(&self) -> Option<Curve> {
        let (channels, _) = profile_parts(&self.profile).ok()?;
        let fc = &self.profile[ROOT];
        let index = fc["Controls"]
            .as_array()?
            .iter()
            .position(|c| c["Identifier"] == self.control)?;
        let c = &fc["Controls"][index];
        let channel = &channels[index];
        let g = transfer::assigned_curve(fc, c)?;
        let lpc = self.control.starts_with("/lpc/");
        // Un inventaire V289 vide laisse la courbe identifier la source du rejeu.
        // Si des sondes sont déclarées, une seule doit correspondre.
        let listed = fc["TemperatureSensors"]
            .as_array()
            .is_some_and(|v| !v.is_empty());
        if !channel.enabled
            || channel.manual
            || channel.hidden
            || !(lpc
                || self.control.starts_with("NVApiWrapper/")
                || super::compatibility::replay_pair(&self.control, &self.tach))
            || saved_tach(fc, index)? != self.tach
            || g["SelectedTempSource"]["Identifier"] != self.source
            || transfer::temperature_links(fc, &self.source)? != usize::from(listed)
            || !transfer::standard_limits(c, Some(g))
        {
            return None;
        }
        let points = graph(g)?.points;
        if points[0][0] < 0.
            || points.last()?[0] > 125.
            || points.last()?[1] != 100.
            || points
                .windows(2)
                .any(|w| w[0][0] >= w[1][0] || w[0][1] > w[1][1])
        {
            return None;
        }
        let h = &g["HysteresisConfig"];
        let integer = |x: &Value, max: u8| {
            let n = x.as_f64()?;
            (n.fract() == 0. && (0.0..=f64::from(max)).contains(&n)).then_some(n as u8)
        };
        let direction = |suffix: &str| {
            let step = integer(&c[format!("SelectedCommandStep{suffix}")], 100)?;
            if step == 0 {
                return None;
            }
            Some(Direction {
                band: integer(&h[format!("HysteresisValue{suffix}")], 30)?,
                delay: integer(&h[format!("ResponseTime{suffix}")], 120)?,
                step: f64::from(step),
                ticks: 0,
            })
        };
        let stop = integer(&c["SelectedStop"], 100)?;
        let start = integer(&c["SelectedStart"], 100)?;
        (start >= stop).then_some(Curve {
            points,
            up: direction("Up")?,
            down: direction("Down")?,
            ignore_limits: h["IgnoreHysteresisAtLimits"].as_bool()?,
            start: start.into(),
            stop: stop.into(),
            lpc,
        })
    }
}

impl Curve {
    fn duty(&self, temp: u8) -> f64 {
        let t = f32::from(temp);
        for pair in self.points.windows(2) {
            let [x, a] = pair[0];
            let [y, b] = pair[1];
            if t <= y {
                return f64::from(a + (b - a) * (t - x).max(0.) / (y - x));
            }
        }
        100.
    }

    // Restituer la résolution observée sans réinjecter l'arrondi dans la rampe.
    fn reported(&self, percent: f64) -> f64 {
        if self.lpc {
            ((percent * 255. / 100.).floor() * 100_000. / 255.).round() / 1000.
        } else {
            percent.round()
        }
    }
}

struct Controller {
    curve: Curve,
    anchor: u8,
    target: f64,
    ramp: f64,
    output: f64,
    kick_left: u8,
}

impl Controller {
    fn new(curve: Curve, initial: f64, first: u8) -> Self {
        // La première consigne est le seul retour de commande de la capture.
        // À l'arrêt, l'ancienne température est inconnue. Prendre le haut de la
        // zone d'arrêt évite de réveiller le groupe sur une simple oscillation.
        let distance = |t| {
            let value = curve.reported(curve.duty(t));
            if initial == 0. && value <= curve.stop {
                0.
            } else {
                (value - initial).abs()
            }
        };
        let nearest = if initial == 0. { 125 } else { first };
        let (anchor, _) = (0..=125u8)
            .map(|t| (t, distance(t)))
            .min_by(|(a, x), (b, y)| {
                x.total_cmp(y)
                    .then_with(|| a.abs_diff(nearest).cmp(&b.abs_diff(nearest)))
            })
            .unwrap();
        let target = curve.duty(anchor);
        Self {
            curve,
            anchor,
            target,
            ramp: target,
            output: initial,
            kick_left: 0,
        }
    }

    fn advance(&mut self, sample: &Sample) -> f64 {
        let t = sample.temperature_c;
        let c = &mut self.curve;
        // Borne haute prioritaire, y compris pendant une reprise sans rotation confirmée.
        if f32::from(t) >= c.points.last().unwrap()[0] {
            self.anchor = t;
            self.target = 100.;
            self.ramp = 100.;
            self.output = 100.;
            self.kick_left = 0;
            c.up.ticks = 0;
            c.down.ticks = 0;
            return self.output;
        }
        // Hypothèse de rejeu V289 : en butée basse, les deux délais progressent
        // indépendamment. Un seul échantillon froid ne court-circuite pas la rampe.
        let edge = c.ignore_limits && f32::from(t) <= c.points[0][0];
        let rise = c.up.ready(edge || t >= self.anchor + c.up.band);
        let fall = c.down.ready(edge || self.anchor >= t + c.down.band);
        if rise || fall {
            self.anchor = t;
            self.target = c.duty(t);
        }
        self.ramp = self
            .target
            .clamp(self.ramp - c.down.step, self.ramp + c.up.step);
        // Une impulsion peut dépasser la rampe. Borner la baisse depuis la
        // valeur effectivement proposée avant d'évaluer le seuil d'arrêt.
        let demand = self.ramp.max(self.output - c.down.step);
        let wanted = c.reported(demand);
        let below = wanted < c.stop || wanted == 0.;
        let boundary = wanted == c.stop && (self.output == 0. || c.duty(t) < c.stop);
        if below || boundary {
            self.output = 0.;
            self.kick_left = 0;
        } else if self.output == 0. && c.start > 0. {
            // Impulsion initiale, puis deux pas au plus sans rotation.
            // Ce plafond de rejeu ne constitue pas une protection matérielle.
            self.output = c.start;
            self.kick_left = 2;
        } else if self.kick_left > 0 && sample.rpm == 0. {
            self.kick_left -= 1;
        } else {
            self.kick_left = 0;
            self.output = demand.min(self.output + c.up.step);
            if sample.rpm == 0. && self.ramp > c.stop {
                self.output = self.output.max(c.start);
            }
        }
        c.reported(self.output)
    }
}

pub(crate) fn run(input: impl Read) -> Result<Value, String> {
    const INVALID: &str = "Invalid offline cooling trace.";
    let mut bytes = Vec::new();
    input
        .take(archive::PROFILE_MAX as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| INVALID)?;
    if bytes.len() > archive::PROFILE_MAX {
        return Err(INVALID.into());
    }
    let replay: Replay =
        serde_json::from_slice(bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&bytes))
            .map_err(|_| INVALID)?;
    let samples = &replay.samples;
    if !(1..=3600).contains(&samples.len())
        || !(0.0..=100.).contains(&replay.initial_percent)
        || samples.iter().enumerate().any(|(i, s)| {
            s.temperature_c > 125
                || !(0.0..=30_000.).contains(&s.rpm)
                || s.at_ms
                    .checked_sub(samples[0].at_ms)
                    .is_none_or(|elapsed| elapsed.abs_diff(i as u64 * 1000) > 240)
        })
        || samples
            .windows(2)
            .any(|w| !matches!(w[1].at_ms.checked_sub(w[0].at_ms), Some(880..=1120)))
    {
        return Err(INVALID.into());
    }
    let curve = replay
        .curve()
        .ok_or("Unsupported or ambiguous cooling profile.")?;
    let mut control = Controller::new(curve, replay.initial_percent, samples[0].temperature_c);
    let mut forecast = Vec::with_capacity(samples.len());
    let mut zero_rpm = 0;
    for sample in samples {
        if control.output > 0. && sample.rpm == 0. {
            zero_rpm += 1;
        }
        forecast.push(control.advance(sample));
    }
    Ok(json!({"mode":"offline","write_access":"refused",
        "predicted_pct":forecast,"zero_rpm_after_positive":zero_rpm}))
}

#[cfg(test)]
mod tests;
