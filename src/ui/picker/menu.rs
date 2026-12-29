//! Liste du sélecteur : recherche, défilement et plan des écrans.
use super::*;

pub(super) fn screen_diagram(screens: &[Area], width: i32) -> Vec<Area> {
    // Keep capture order. Tiny, overlapping and mirrored layouts still have full text rows.
    if !(1..=6).contains(&screens.len()) || screens.iter().any(|a| a[2] <= 0 || a[3] <= 0) {
        return vec![];
    }
    let edge = |axis: usize| {
        let low = screens.iter().map(|a| i64::from(a[axis])).min().unwrap();
        let high = screens
            .iter()
            .map(|a| i64::from(a[axis]) + i64::from(a[axis + 2]))
            .max()
            .unwrap();
        (low, (high - low) as f64)
    };
    let (left, w) = edge(0);
    let (top, h) = edge(1);
    let scale = (f64::from(width - 42) / w).min(128. / h);
    let mut result: Vec<Area> = Vec::new();
    for &[x, y, dx, dy] in screens {
        let mapped = [
            ((f64::from(width) - w * scale) * 0.5 + (i64::from(x) - left) as f64 * scale).round()
                as i32
                + 3,
            51 + ((128. - h * scale) * 0.5 + (i64::from(y) - top) as f64 * scale).round() as i32
                + 3,
            (f64::from(dx) * scale).round() as i32 - 6,
            (f64::from(dy) * scale).round() as i32 - 6,
        ];
        let [l, t, u, v] = mapped;
        if u < 38
            || v < 32
            || result
                .iter()
                .any(|&[x, y, w, h]| x < l + u && l < x + w && y < t + v && t < y + h)
        {
            return Vec::new();
        }
        result.push(mapped);
    }
    result
}

#[test]
fn monitor_diagram_preserves_dxgi_order_position_and_safe_click_targets() {
    let screens = [
        [-1920, 0, 1920, 1080],
        [0, 0, 2560, 1440],
        [2560, -250, 900, 1600],
    ];
    let [left, main, right]: [Area; 3] = screen_diagram(&screens, 440).try_into().unwrap();
    assert!(left[0] + left[2] < main[0] && main[0] + main[2] < right[0]);
    assert!(left[2] < main[2] && right[1] < main[1]);
    assert!(right[2] < right[3]);
    let vertical = screen_diagram(&[[0, 1080, 1920, 1080], [0, 0, 1920, 1080]], 400);
    assert!(vertical[1][1] + vertical[1][3] < vertical[0][1]);
    for bad in [
        &[][..],
        &[[0, 0, 0, 0]][..],
        &[[0, 0, 640, 480]; 2][..],
        &[[0, 0, 1920, 1080], [30000, 0, 800, 600]][..],
    ] {
        assert!(screen_diagram(bad, 390).is_empty());
    }
}

#[derive(Default)]
pub(super) struct Menu {
    pub(super) diagram: Vec<Area>,
    pub(super) names: Vec<String>,
    pub(super) selected: Option<usize>,
    pub(super) filtered: Vec<usize>,
    pub(super) rows: usize,
    pub(super) focus: usize,
    pub(super) top: usize,
    pub(super) dragging: bool,
    wheel_rest: i32,
}

impl Menu {
    pub(super) fn translated(id: u32, list: &[impl AsRef<str>], selected: Option<usize>) -> Self {
        if literal_value(id) || matches!(id, 4320..=4325 | 4450) || i18n::current() == 0 {
            return Self::new(list, selected);
        }
        let label = |s: &str| {
            if id == 564 {
                rule_title(s)
            } else {
                tr(s).into_owned()
            }
        };
        Self::from_names(list.iter().map(|s| label(s.as_ref())).collect(), selected)
    }

    pub(super) fn new(list: &[impl AsRef<str>], selected: Option<usize>) -> Self {
        Self::from_names(
            list.iter().map(|s| s.as_ref().to_owned()).collect(),
            selected,
        )
    }

    pub(super) fn from_names(names: Vec<String>, selected: Option<usize>) -> Self {
        let mut m = Self {
            rows: names.len().min(MAX_ROWS),
            names,
            selected,
            ..Self::default()
        };
        m.filter("");
        m
    }

    pub(super) fn search(&self) -> bool {
        self.names.len() > 8
    }

    pub(super) fn start(&self) -> i32 {
        if self.search() {
            98
        } else if !self.diagram.is_empty() {
            193
        } else {
            49
        }
    }

    pub(super) fn filter(&mut self, query: &str) {
        let match_text = workbench::fold(query);
        self.filtered.clear();
        self.filtered.extend((0..self.names.len()).filter(|&i| {
            match_text.is_empty() || workbench::fold(&self.names[i]).contains(&match_text)
        }));
        self.focus = self
            .selected
            .and_then(|n| self.filtered.iter().position(|&i| i == n))
            .unwrap_or_default();
        self.top = 0;
        self.wheel_rest = 0;
        self.move_by(0);
    }

    pub(super) fn move_by(&mut self, delta: isize) {
        self.focus = self
            .focus
            .saturating_add_signed(delta)
            .min(self.filtered.len().saturating_sub(1));
        self.top = self
            .top
            .min(self.focus)
            .max((self.focus + 1).saturating_sub(self.rows));
    }

    pub(super) fn max_top(&self) -> usize {
        self.filtered.len().saturating_sub(self.rows)
    }

    fn set_top(&mut self, top: usize) {
        self.top = top.min(self.max_top());
        let last = (self.top + self.visible().len()).saturating_sub(1);
        self.focus = self.focus.clamp(self.top, last);
    }

    pub(super) fn wheel(&mut self, w: WPARAM) {
        let dir = native::wheel_steps(w, &mut self.wheel_rest);
        self.scroll_rows(-3 * dir as isize);
    }

    pub(super) fn scroll_rows(&mut self, delta: isize) {
        self.set_top(self.top.saturating_add_signed(delta));
    }

    pub(super) fn height(&self) -> i32 {
        self.rows as i32 * ROW
    }

    fn thumb(&self) -> Option<[i32; 2]> {
        let max_top = self.max_top();
        if max_top == 0 {
            return None;
        }
        let height = self.height();
        let h = (height * self.rows as i32 / self.filtered.len() as i32).max(16);
        let pos = (height - h) * self.top as i32 / (max_top as i32).max(1);
        Some([self.start() + pos, h])
    }

    pub(super) fn scroll_bar(&mut self, py: i32) {
        let Some([_, size]) = self.thumb() else {
            return;
        };
        let travel = self.height() - size;
        let pos = (py - self.start() - size / 2).clamp(0, travel);
        let travel = travel as usize;
        self.set_top((self.max_top() * pos as usize + travel / 2) / travel);
    }

    pub(super) fn get(&self) -> Option<usize> {
        self.filtered.get(self.focus).copied()
    }

    pub(super) fn screen(&self, id: u32) -> Option<usize> {
        let index = id.checked_sub(SCREEN_FIRST)? as usize;
        (index < self.diagram.len()).then_some(index)
    }

    pub(super) fn row(&self, id: u32) -> usize {
        self.top + (id - FIRST_ROW) as usize
    }

    pub(super) fn visible(&self) -> impl ExactSizeIterator<Item = usize> + '_ {
        self.filtered.iter().copied().skip(self.top).take(self.rows)
    }
}

pub(super) fn draw_menu(dc: HDC, m: &Menu, [w, h]: Pt) {
    if m.search() {
        frame(dc, [12, 43, w - 24, 41], 8, BOX, CONTROL_LINE);
        label(dc, &tr("Filtrer"), [25, 43, 60, 41], 14, 500, SOFT);
        block(dc, [81, 52, 1, 22], CONTROL_LINE);
    }
    if m.filtered.is_empty() {
        mid(
            dc,
            &tr("Aucun résultat"),
            [10, m.start(), w - 20, 75],
            15,
            500,
            SOFT,
        );
    }
    if let Some([top, slider]) = m.thumb() {
        rounded(dc, [w - 9, m.start(), 4, m.height()], 2, BOX);
        rounded(dc, [w - 9, top, 4, slider], 2, SOFT);
    }
    if m.search() {
        let n = m.filtered.len();
        let count = if n == 0 {
            "0".into()
        } else {
            format!("{} / {n}", m.focus + 1)
        };
        label(
            dc,
            &tr("Entrée pour choisir"),
            [17, h - 34, w - 125, 26],
            13,
            400,
            SOFT,
        );
        end(dc, &count, [w - 104, h - 34, 86, 26], 13, SOFT)
    }
}
