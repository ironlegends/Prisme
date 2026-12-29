//! Une ligne de la liste : icône, nom, éditeur, barre et valeurs.
use super::*;
use crate::monitor::apps::file::ICON;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Line {
    /// L’application, ou le numéro du processus.
    pub id: u32,
    pub detail: String,
    /// Icône, ou une lettre sur un carré. Une ligne de processus n’en a pas.
    pub mark: Option<(Option<Arc<[u8]>>, bool)>,
    /// Valeur, puis force de sa teinte dans le tableau.
    pub cells: Vec<(String, f32)>,
    pub widths: Vec<i32>,
    pub bar: Option<(f32, u32)>,
    pub on: bool,
    /// En-tête d’un détail : la flèche ramène à la liste.
    pub back: bool,
}
impl Line {
    pub(super) fn new(app: &App) -> Self {
        Self {
            id: app.id,
            detail: publisher(app),
            mark: Some((app.main.file.icon(), app.kind == Group::Windows)),
            ..Self::default()
        }
    }
    /// Ce que lit un lecteur d’écran, sans la valeur qui change chaque seconde.
    pub fn spoken(&self, title: &str) -> String {
        format!("{title} · {}", self.detail)
    }
}

pub fn draw(dc: HDC, title: &str, [_, _, w, h]: Area, line: &Line, fill: u32) {
    let mut left = 8;
    if line.back {
        icon(dc, "\u{E72B}", [2, 0, 26, h], 14, SOFT);
        left = 32;
    }
    if let Some((picture, windows)) = &line.mark {
        let a = [left, (h - 28) / 2, 28, 28];
        match picture {
            Some(px) => paste(dc, a, px, fill),
            None => {
                rounded(dc, a, 6, if *windows { 0x3b5368 } else { BOX });
                let letter = title.chars().find(|c| c.is_alphanumeric());
                let letter: String = letter.into_iter().flat_map(char::to_uppercase).collect();
                mid(dc, &letter, a, 14, 600, SOFT);
            }
        }
        left += 38;
    }
    let mut right = w - 6;
    for ((text, heat), width) in line.cells.iter().zip(&line.widths).rev() {
        let a = [right - width, 0, *width, h];
        if *heat > 0. {
            let glow = [a[0] + 4, 4, width - 4, h - 8];
            rounded(dc, glow, 5, tint(fill, ACCENT, 0.05 + heat * 0.4));
        }
        end(dc, text, [a[0], 0, width - 6, h], 13, INK);
        right -= width;
    }
    if let Some((share, ink)) = line.bar {
        let width = (w / 5).clamp(48, 120);
        right -= width + 4;
        let track = [right, h / 2 - 3, width, 6];
        rounded(dc, track, 3, BOX);
        let part = (width as f32 * share).round() as i32;
        if part > 0 {
            block(dc, [right, h / 2 - 3, part, 6], ink);
        }
        right -= 8;
    }
    let width = right - left - 4;
    label(dc, title, [left, h / 2 - 18, width, 20], 14, 600, INK);
    label(dc, &line.detail, [left, h / 2, width, 17], 12, 400, SOFT);
}

/// L’icône garde sa transparence : elle est mêlée au fond de la ligne avant la copie.
fn paste(dc: HDC, a: Area, px: &[u8], fill: u32) {
    let [_, r, g, b] = fill.to_be_bytes().map(u32::from);
    let mixed: Vec<u32> = px
        .as_chunks::<4>()
        .0
        .iter()
        .map(|p| {
            let over = 255 - u32::from(p[3]);
            let c = |top: u8, under: u32| (u32::from(top) + under * over / 255).min(255);
            c(p[2], r) << 16 | c(p[1], g) << 8 | c(p[0], b)
        })
        .collect();
    blit(dc, a, &mixed, ICON as i32, ICON as i32);
}
