//! Versioned, target-bound calibration draft for the mock; never a control grant.
use super::{
    calibration_curve::Calibration,
    pilot::sweep::{Report, Row},
};
use serde::{Deserialize, Serialize};
use std::io::Read;

const FORMAT: &str = "prisme.case-fan-calibration.simulation.v1";
const MAX_BYTES: u64 = 2048;

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Draft<'a> {
    format: &'a str,
    target: &'a str,
    stall: [u8; 2],
    start: [u8; 2],
    rows: Vec<Row>,
}

impl Draft<'_> {
    fn table(&self, target: &str) -> Option<Calibration> {
        let slot = target.strip_prefix("fixture/")?;
        let [[stalled, spinning], [idle, restarted]] =
            [self.stall, self.start].map(|b| b.map(i32::from));
        if self.format != FORMAT
            || self.target != target
            || slot.is_empty()
            || slot.len() > 64
            || !slot
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
            || !(30 <= stalled
                && stalled < spinning
                && stalled <= idle
                && idle < restarted
                && spinning <= restarted
                && restarted <= 80)
            || self.rows.iter().any(|&(duty, rpm, avoid)| {
                !(spinning..=80).contains(&duty)
                    || !(200..=15_000).contains(&rpm)
                    || avoid != (duty < restarted)
            })
            || !self.rows.iter().any(|row| row.0 == spinning)
        {
            return None;
        }
        let initial = self.rows.iter().find(|row| row.0 == restarted)?.1;
        if !self.rows.iter().any(|row| !row.2 && row.1 != initial) {
            return None; // A single distinct speed cannot define an RPM range.
        }
        Calibration::from_rows(self.rows.iter().copied().map(Some))
    }
}

pub(super) fn encode(target: &str, report: Report) -> Option<Vec<u8>> {
    let draft = Draft {
        format: FORMAT,
        target,
        stall: report.stall?,
        start: report.start?,
        rows: report.rows,
    };
    draft.table(target)?;
    let bytes = serde_json::to_vec(&draft).ok()?;
    (bytes.len() <= MAX_BYTES as usize).then_some(bytes)
}

pub(super) fn reopen(reader: impl Read, expected: &str) -> Option<Calibration> {
    let mut bytes = Vec::new();
    reader.take(MAX_BYTES + 1).read_to_end(&mut bytes).ok()?;
    if bytes.len() > MAX_BYTES as usize {
        return None;
    }
    let draft: Draft<'_> = serde_json::from_slice(&bytes).ok()?;
    draft.table(expected)
}
