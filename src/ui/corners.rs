//! Masques de coins en BGRA prémultiplié, partagés par les contrôles du fil de fenêtre.
use super::*;
use std::collections::HashMap;

fn disk(buf: &mut [u32], radius: i32, rgb: u32) {
    let r = radius as f32;
    let stride = (radius * 2) as usize;
    let [_, red, green, blue] = rgb.to_be_bytes();
    for (i, p) in buf.iter_mut().enumerate() {
        let u = (i % stride) as f32 + 0.5 - r;
        let v = (i / stride) as f32 + 0.5 - r;
        let a = ((r + 0.5 - (u * u + v * v).sqrt()).clamp(0., 1.) * 255.).round() as u8;
        let pre = |k: u8| ((u16::from(a) * u16::from(k) + 127) / 255) as u8;
        *p = u32::from_be_bytes([a, pre(red), pre(green), pre(blue)]);
    }
}
// Un seul DC pour les masques. Les couleurs animées ne remplissent jamais le cache.
#[derive(Default)]
struct Cache {
    source: HDC,
    masks: HashMap<(i32, u32), HBITMAP>,
}
thread_local! {static CACHE:RefCell<Cache>=RefCell::new(Cache::default());}
impl Drop for Cache {
    fn drop(&mut self) {
        // SAFETY: chaque masque appartient au cache. Aucun ne reste sélectionné entre deux dessins.
        unsafe {
            if !self.source.is_null() {
                DeleteDC(self.source);
            }
            for (_, bmp) in self.masks.drain() {
                DeleteObject(bmp);
            }
        }
    }
}
pub fn release() {
    CACHE.with_borrow_mut(|c| *c = Cache::default());
}
impl Cache {
    fn mask(&mut self, dc: HDC, r: i32, c: u32) -> Option<HBITMAP> {
        if let Some(bmp) = self.masks.get(&(r, c)) {
            return Some(*bmp);
        }
        if self.masks.len() >= 96 {
            return None;
        }
        let size = 2 * r;
        let header = dib_info(size, size);
        let mut pixels = null_mut();
        // SAFETY: rayon physique borné à 40. Les lignes 32 bpp sont déjà alignées.
        // Uniquement à la création, avant la première sélection dans le DC source.
        unsafe {
            if self.source.is_null() {
                self.source = CreateCompatibleDC(dc);
            }
            if self.source.is_null() {
                return None;
            }
            let bmp = CreateDIBSection(dc, &header, DIB_RGB_COLORS, &mut pixels, null_mut(), 0);
            if bmp.is_null() {
                return None;
            }
            if pixels.is_null() {
                DeleteObject(bmp);
                return None;
            }
            let buf = std::slice::from_raw_parts_mut(pixels.cast::<u32>(), (size * size) as usize);
            disk(buf, r, c);
            self.masks.insert((r, c), bmp);
            Some(bmp)
        }
    }
}
pub fn rounded_mask(dc: HDC, rc: &RECT, radius: i32, col: u32) -> bool {
    let [_, red, green, blue] = col.to_be_bytes();
    if red != green || red != blue {
        return false;
    }
    let w = rc.right - rc.left;
    let h = rc.bottom - rc.top;
    let r = radius.min(w / 2).min(h / 2);
    if !(4..=40).contains(&r) {
        return false;
    }
    CACHE.with_borrow_mut(|cache| {
        let Some(bmp) = cache.mask(dc, r, col) else {
            return false;
        };
        let dst = [(rc.left, 0), (rc.right - r, r)];
        let rows = [(rc.top, 0), (rc.bottom - r, r)];
        // SAFETY: chaque copie reste dans son quart de disque. Les handles sélectionnés
        // et la couleur du pinceau du DC sont restaurés avant la sortie.
        unsafe {
            let old = SelectObject(cache.source, bmp);
            if old.is_null() {
                return false;
            }
            let blend = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                BlendFlags: 0,
                SourceConstantAlpha: 255,
                AlphaFormat: AC_SRC_ALPHA as u8,
            };
            let ok = rows.into_iter().all(|(y, ty)| {
                dst.into_iter().all(|(x, tx)| {
                    GdiAlphaBlend(dc, x, y, r, r, cache.source, tx, ty, r, r, blend) != 0
                })
            });
            SelectObject(cache.source, old);
            if !ok {
                return false;
            }
            let brush = GetStockObject(DC_BRUSH);
            let saved = SetDCBrushColor(dc, color(col));
            if w > 2 * r {
                FillRect(
                    dc,
                    &RECT {
                        left: rc.left + r,
                        right: rc.right - r,
                        ..*rc
                    },
                    brush,
                );
            }
            if h > 2 * r {
                for (x, _) in dst {
                    FillRect(
                        dc,
                        &RECT {
                            left: x,
                            right: x + r,
                            top: rc.top + r,
                            bottom: rc.bottom - r,
                        },
                        brush,
                    );
                }
            }
            SetDCBrushColor(dc, saved);
        }
        true
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn coverage_is_symmetric_premultiplied_and_transparent_outside_the_disk() {
        let mut p = [0; 24 * 24];
        disk(&mut p, 12, 0x80ff55);
        assert_eq!(p[0], 0);
        assert_eq!(p[12 * 24 + 12], 0xff80ff55);
        assert!(p.iter().any(|v| *v >> 24 > 0 && *v >> 24 < 255));
        for (i, v) in p.iter().enumerate() {
            let [a, r, g, b] = v.to_be_bytes();
            assert_eq!(g, a);
            assert!(r <= a && b <= r);
            assert_eq!(p[24 * (i % 24) + i / 24], *v);
            assert_eq!(p[p.len() - i - 1], *v);
        }
    }
}
