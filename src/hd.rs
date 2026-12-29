//! Lissage de l’effet HD.

/// Pondération du nouvel échantillon dans l’effet HD.
pub fn weight(smoothing: f64) -> f64 {
    if smoothing <= 0.0 {
        1.0
    } else if smoothing.is_nan() {
        smoothing
    } else {
        (1.0 - smoothing / 100.0).max(0.05)
    }
}

pub fn blend(previous: f64, current: f64, smoothing: f64) -> f64 {
    let factor = weight(smoothing);
    factor * current + (1.0 - factor) * previous
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn active_profile() {
        assert_eq!(weight(50.0), 0.5);
        assert_eq!(blend(0., 255., 50.), 127.5);
        assert_eq!(blend(127.5, 0., 50.), 63.75);
        assert_eq!(weight(100.), 0.05);
    }
}
