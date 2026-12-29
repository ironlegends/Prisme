//! Import des calibrations enregistrées. Aucun accès au matériel.
mod curve;
pub(crate) use curve::Calibration;
use serde_json::Value;

impl Calibration {
    pub fn read(value: &Value, custom: Option<[i32; 2]>) -> Option<Self> {
        if let Some(range) = custom {
            return Self::linear(range);
        }
        Self::from_rows(rows(value)?)
    }
}

fn rows(value: &Value) -> Option<impl Iterator<Item = Option<(i32, i32, bool)>>> {
    Some(value.as_array()?.iter().map(|row| {
        Some((
            i32::try_from(row[0].as_u64()?).ok()?,
            i32::try_from(row[1].as_u64()?).ok()?,
            row[2].as_bool()?,
        ))
    }))
}

/// Bounds of valid, non-avoided points, not a continuous achievable range.
pub(crate) fn imported_bounds(value: &Value) -> Option<[i32; 2]> {
    let mut bounds = None::<[i32; 2]>;
    curve::visit_rows(rows(value)?, |_, rpm, avoid| {
        if !avoid {
            let [lo, hi] = bounds.unwrap_or([rpm, rpm]);
            bounds = Some([lo.min(rpm), hi.max(rpm)]);
        }
    })?;
    bounds
}
#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn cooling_inverse_uses_only_usable_segments_and_keeps_zero_distinct() {
        let c = Calibration::read(
            &json!([
                [0, 0, false],
                [20, 0, false],
                [40, 800, false],
                [70, 1400, true],
                [100, 2000, false]
            ]),
            None,
        )
        .unwrap();
        assert_eq!(c.duty(0), Some(0));
        assert_eq!(c.duty(400), Some(30));
        assert_eq!(c.duty(800), Some(40));
        assert_eq!(c.duty(900), None);
        assert_eq!(c.duty(1400), None);
        assert_eq!(c.rpm(40), Some(800));
        assert_eq!(c.rpm(65), None);
        assert_eq!(c.duty(2400), None);
        let c = Calibration::read(&Value::Null, Some([500, 2500])).unwrap();
        assert_eq!(c.duty(0), Some(0));
        assert_eq!(c.duty(200), None);
        assert_eq!(c.duty(500), None);
        assert_eq!(c.duty(700), Some(10));
    }
}
