//! Decode a mapped, reduced DXGI frame in its desktop orientation.
use super::*;

/// IEEE 754 binary16. Clamp out-of-gamut negative light and reject non-finite values.
fn linear(units: u16) -> f32 {
    let exp = (units >> 10) & 31;
    let fraction = u32::from(units & 1023);
    if units >> 15 != 0 || exp == 31 {
        0.
    } else if exp == 0 {
        fraction as f32 / 16_777_216.
    } else {
        f32::from_bits(((u32::from(exp) + 112) << 23) | (fraction << 13))
    }
}

fn color(rgb: [f32; 3]) -> [u8; 3] {
    // Common compression factor preserves hue in bright highlights.
    let peak = rgb.into_iter().fold(0.0_f32, f32::max);
    let factor = if peak <= 0.6 {
        1.
    } else {
        (1. - 0.16 / (peak - 0.2)) / peak
    };
    // The transfer curve is fixed. A lookup avoids three powers per pixel per frame.
    static TABLE: std::sync::OnceLock<[u8; 4097]> = std::sync::OnceLock::new();
    let table = TABLE.get_or_init(|| {
        std::array::from_fn(|i| {
            let c = i as f32 / 4096.;
            let encoded = if c <= 0.0031308 {
                c * 12.92
            } else {
                1.055 * c.powf(1. / 2.4) - 0.055
            };
            (255. * encoded).round() as u8
        })
    });
    rgb.map(|v| table[((v * factor * 4096.).round() as usize).min(4096)])
}

pub(super) fn swaps_axes(rot: DXGI_MODE_ROTATION) -> bool {
    matches!(
        rot,
        DXGI_MODE_ROTATION_ROTATE90 | DXGI_MODE_ROTATION_ROTATE270
    )
}

// SAFETY: The caller verifies pitch, non-null source, positive dimensions and matching destination length.
// Each source row contains w contiguous BGRA8 or RGBA16F pixels. Padding is never referenced.
pub(super) unsafe fn convert_frame(
    src: *const u8,
    pitch: usize,
    [w, h]: [usize; 2],
    out: &mut [[u8; 3]],
    [ow, oh]: [usize; 2],
    rot: DXGI_MODE_ROTATION,
    float: bool,
) {
    if !float
        && matches!(
            rot,
            DXGI_MODE_ROTATION_UNSPECIFIED | DXGI_MODE_ROTATION_IDENTITY
        )
    {
        unsafe {
            resize(src, pitch, [w, h], out, [ow, oh]);
        }
        return;
    }
    let [tw, th] = if swaps_axes(rot) { [oh, ow] } else { [ow, oh] };
    let bpp = if float { 8 } else { 4 };
    let row = |y: usize| unsafe { std::slice::from_raw_parts(src.add(y * pitch), w * bpp) };
    let load = |row: &[u8], x: usize, k: usize| {
        if float {
            let i = x * 8 + k * 2;
            linear(u16::from_le_bytes([row[i], row[i + 1]]))
        } else {
            row[x * 4 + 2 - k] as f32
        }
    };
    for y in 0..th {
        let (y0, y1, ty) = axis(y, h, th);
        let (a, b) = (row(y0), row(y1));
        for x in 0..tw {
            let (x0, x1, tx) = axis(x, w, tw);
            let rgb = std::array::from_fn(|k| {
                let top = load(a, x0, k) * (1. - tx) + load(a, x1, k) * tx;
                let bottom = load(b, x0, k) * (1. - tx) + load(b, x1, k) * tx;
                top * (1. - ty) + bottom * ty
            });
            let idx = match rot {
                DXGI_MODE_ROTATION_ROTATE90 => x * ow + (ow - 1 - y),
                DXGI_MODE_ROTATION_ROTATE180 => (oh - 1 - y) * ow + (ow - 1 - x),
                DXGI_MODE_ROTATION_ROTATE270 => (oh - 1 - x) * ow + y,
                _ => y * ow + x,
            };
            out[idx] = if float {
                color(rgb)
            } else {
                rgb.map(|v| (v + 0.5) as u8)
            };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rotated_landscape_preserves_rgb_and_strides() {
        let data = [
            1u8, 0, 255, 0, 2, 0, 255, 0, 3, 0, 255, 0, 99, 99, 99, 99, 4, 0, 255, 0, 5, 0, 255, 0,
            6, 0, 255, 0, 98, 98, 98, 98,
        ];
        for (orientation, expected) in [
            (DXGI_MODE_ROTATION_ROTATE90, [4, 1, 5, 2, 6, 3]),
            (DXGI_MODE_ROTATION_ROTATE270, [3, 6, 2, 5, 1, 4]),
            (DXGI_MODE_ROTATION_ROTATE180, [6, 5, 4, 3, 2, 1]),
        ] {
            let mut out = [[0; 3]; 6];
            let target = if orientation == DXGI_MODE_ROTATION_ROTATE180 {
                [3, 2]
            } else {
                [2, 3]
            };
            unsafe {
                convert_frame(
                    data.as_ptr(),
                    16,
                    [3, 2],
                    &mut out,
                    target,
                    orientation,
                    false,
                );
            }
            assert_eq!(out.map(|v| v[2]), expected);
            assert!(out.iter().all(|v| v[0] == 255 && v[1] == 0));
        }
    }
    #[test]
    fn floating_point_highlights_roll_off_without_a_white_color_cast() {
        let bytes = [
            0x0000u16, 0x8000, 0x7e00, 0x3c00, 0x4000, 0x3800, 0x0000, 0x3c00, 0x4400, 0x3c00,
            0x0000, 0,
        ];
        let mut out = [[0; 3]; 3];
        unsafe {
            convert_frame(
                bytes.as_ptr().cast(),
                24,
                [3, 1],
                &mut out,
                [3, 1],
                DXGI_MODE_ROTATION_IDENTITY,
                true,
            );
        }
        assert_eq!(out[0], [0; 3]);
        assert!(out[1][0] > out[1][1] && out[1][1] > 0);
        assert_eq!(out[1][2], 0);
        assert!(out[2][0] > out[1][0] && out[2][0] < 255);
    }
}
