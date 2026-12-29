//! Réglages des cartes de mesures, enregistrés avec chaque scène.
use super::*;

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum ChartStyle {
    Line,
    Bars,
    Points,
}

impl ChartStyle {
    pub const ALL: [Self; 3] = [Self::Line, Self::Bars, Self::Points];

    pub const fn name(self) -> &'static str {
        match self {
            Self::Line => "Courbe",
            Self::Bars => "Barres",
            Self::Points => "Points",
        }
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct Dashboard {
    pub colors: [Color; 4],
    pub styles: [ChartStyle; 4],
    pub items: [crate::history::Metric; 4],
    pub sizes: [u8; 4],
    pub window: u8,
    #[serde(skip_serializing_if = "Dashboard::first")]
    pub page: u8,
    #[serde(skip_serializing_if = "Dashboard::empty")]
    pub pages: [Option<DashboardPage>; 4],
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub compact: bool,
    #[serde(skip_serializing_if = "Dashboard::no_limits")]
    pub limits: [u32; 4],
}

// Le tableau actif conserve les champs des profils antérieurs. Seules les
// pages inactives modifiées occupent une place dans le tableau de sauvegarde.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct DashboardPage {
    colors: [Color; 4],
    styles: [ChartStyle; 4],
    items: [crate::history::Metric; 4],
    sizes: [u8; 4],
    window: u8,
    compact: bool,
    limits: [u32; 4],
}

impl DashboardPage {
    pub(super) fn valid(&self) -> bool {
        self.window < 4
            && self.sizes.iter().all(|n| (3..=6).contains(n))
            && self
                .items
                .iter()
                .zip(self.limits)
                .all(|(item, limit)| limit <= item.max_limit())
    }
}

impl Default for Dashboard {
    fn default() -> Self {
        use crate::history::Metric::*;
        Self {
            items: [Cpu, Ram, Gpu, Temperature],
            sizes: [4; 4],
            colors: [
                [198, 242, 78],
                [124, 211, 251],
                [205, 168, 255],
                [255, 169, 101],
            ],
            styles: [ChartStyle::Line; 4],
            window: 0,
            page: 0,
            pages: [None; 4],
            compact: false,
            limits: [0; 4],
        }
    }
}

impl Dashboard {
    pub(super) fn first(n: &u8) -> bool {
        *n == 0
    }

    fn empty(pages: &[Option<DashboardPage>; 4]) -> bool {
        pages.iter().all(Option::is_none)
    }

    fn no_limits(limits: &[u32; 4]) -> bool {
        *limits == [0; 4]
    }

    fn snapshot(&self) -> DashboardPage {
        DashboardPage {
            colors: self.colors,
            styles: self.styles,
            items: self.items,
            sizes: self.sizes,
            window: self.window,
            compact: self.compact,
            limits: self.limits,
        }
    }

    fn restore(&mut self, page: DashboardPage) {
        self.colors = page.colors;
        self.styles = page.styles;
        self.items = page.items;
        self.sizes = page.sizes;
        self.window = page.window;
        self.compact = page.compact;
        self.limits = page.limits;
    }

    fn initial(n: u8) -> DashboardPage {
        use crate::history::Metric::*;
        let mut page = Self::default().snapshot();
        page.items = match n {
            1 => [PrismeCpu, PrismeRam, Cpu, Ram],
            2 => [Temperature, Fans, Power, Gpu],
            3 => [CpuTemperature, CpuRpm, CaseRpm, PumpRpm],
            _ => page.items,
        };
        page
    }

    pub fn reset_page(&mut self) {
        self.restore(Self::initial(self.page));
    }

    pub fn select(&mut self, page: u8) {
        if page == self.page || page >= 4 || self.page >= 4 {
            return;
        }
        let old = self.snapshot();
        self.pages[self.page as usize] = (old != Self::initial(self.page)).then_some(old);
        self.page = page;
        let next = self.pages[page as usize]
            .take()
            .unwrap_or_else(|| Self::initial(page));
        self.restore(next);
    }

    pub(super) fn valid(&self) -> bool {
        self.page < 4
            && self.pages[self.page as usize].is_none()
            && self.snapshot().valid()
            && self.pages.iter().flatten().all(DashboardPage::valid)
    }
}
