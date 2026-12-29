//! Shared percentage/RPM table. No JSON or hardware dependencies.

#[derive(Clone, Copy)]
struct Point {
    duty: i32,
    rpm: i32,
    avoid: bool,
}

pub(crate) struct Calibration {
    points: Vec<Point>,
    custom: bool,
}

fn interpolate(x: i32, a: i32, b: i32, from: i32, to: i32) -> i32 {
    (from * (b - x) + to * (x - a) + (b - a) / 2) / (b - a)
}

pub(super) fn visit_rows(
    rows: impl Iterator<Item = Option<(i32, i32, bool)>>,
    mut visit: impl FnMut(i32, i32, bool),
) -> Option<()> {
    let mut previous = -1;
    for (i, row) in rows.take(257).enumerate() {
        let (duty, rpm, avoid) = row?;
        if i == 256 || duty <= previous || duty > 100 || !(0..=30_000).contains(&rpm) {
            return None;
        }
        visit(duty, rpm, avoid);
        previous = duty;
    }
    (previous >= 0).then_some(())
}

impl Calibration {
    pub(crate) fn linear([low, high]: [i32; 2]) -> Option<Self> {
        (0 <= low && low < high && high <= 30_000).then(|| Self {
            points: vec![
                Point {
                    duty: 0,
                    rpm: low,
                    avoid: false,
                },
                Point {
                    duty: 100,
                    rpm: high,
                    avoid: false,
                },
            ],
            custom: true,
        })
    }

    pub(crate) fn from_rows(rows: impl Iterator<Item = Option<(i32, i32, bool)>>) -> Option<Self> {
        let mut points = Vec::new();
        visit_rows(rows, |duty, rpm, avoid| {
            points.push(Point { duty, rpm, avoid })
        })?;
        Some(Self {
            points,
            custom: false,
        })
    }

    pub fn rpm(&self, duty: i32) -> Option<i32> {
        if duty == 0 && self.custom {
            return Some(0);
        }
        let index = self.points.partition_point(|p| p.duty < duty);
        let right = self.points.get(index)?;
        if right.avoid {
            return None;
        }
        if right.duty == duty {
            return Some(right.rpm);
        }
        let left = self.points.get(index.checked_sub(1)?)?;
        (!left.avoid).then(|| interpolate(duty, left.duty, right.duty, left.rpm, right.rpm))
    }

    // Aucun pont au-dessus d’une zone interdite. Un plateau ou deux branches
    // donnant des consignes différentes ne constituent pas une inversion fiable.
    pub fn duty(&self, rpm: i32) -> Option<i32> {
        if self.points.len() < 2 {
            return None;
        }
        if rpm == 0 && self.rpm(0) == Some(0) {
            return Some(0);
        }
        let mut result = None;
        for pair in self.points.windows(2) {
            let [a, b] = [pair[0], pair[1]];
            let (lo, hi) = if a.rpm <= b.rpm { (a, b) } else { (b, a) };
            if !(lo.rpm..=hi.rpm).contains(&rpm) || lo.avoid || hi.avoid {
                continue;
            }
            if lo.rpm == hi.rpm {
                return None;
            }
            let duty = interpolate(rpm, lo.rpm, hi.rpm, lo.duty, hi.duty);
            if (rpm > 0 && self.rpm(duty)? == 0) || result.is_some_and(|v| v != duty) {
                return None;
            }
            result = Some(duty);
        }
        result
    }
}
