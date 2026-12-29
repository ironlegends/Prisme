//! Consultation et gestion des copies. La restauration reste hors ligne.
use super::*;
use crate::backup::snapshots::{self as store, Preview, Retired, Slot};
use std::path::Path;
use windows_sys::Win32::Foundation::{FILETIME, SYSTEMTIME};

const NAME: &str = "Instantanés";
const NONE: &str = "Aucun instantané";
const EMPTY: &str = "Aucune donnée enregistrée à sauvegarder.";
const FULL: &str = "Les 16 emplacements sont occupés.";
const BAD: &str = "Impossible de vérifier les données locales.";
const UNAVAILABLE: &str = "Commande indisponible.";
const COUNT: usize = 5;

fn timestamp(s: u64) -> Option<String> {
    use windows_sys::Win32::System::Time::FileTimeToSystemTime;
    let n = s.checked_add(11_644_473_600)?.checked_mul(10_000_000)?;
    let time = FILETIME {
        dwLowDateTime: n as u32,
        dwHighDateTime: (n >> 32) as u32,
    };
    let mut t = SYSTEMTIME::default();
    // SAFETY: deux structures de taille fixe, sans chevauchement.
    if unsafe { FileTimeToSystemTime(&time, &mut t) } == 0 {
        return None;
    }
    Some(format!(
        "{:04}-{:02}-{:02}  {:02}:{:02}:{:02} UTC",
        t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond
    ))
}

fn label(slot: &Slot) -> String {
    let title = slot
        .created
        .and_then(timestamp)
        .unwrap_or_else(|| i18n::text("Fichier incompatible."));
    format!("{:02}   ·   {title}", slot.slot)
}
fn problem(e: String) -> String {
    match e.as_str() {
        store::EMPTY => EMPTY,
        store::FULL => FULL,
        _ => BAD,
    }
    .into()
}

#[derive(Default)]
pub(super) struct Browser {
    slots: Vec<Slot>,
    selected: usize,
    preview: Option<Preview>,
    page: usize,
    retired: Option<Retired>,
}
impl Browser {
    fn refresh(&mut self, dir: &Path, preferred: Option<u8>) -> Result<(), String> {
        self.slots.clear();
        self.preview = None;
        self.slots = store::list(dir).map_err(problem)?;
        self.selected = self
            .slots
            .iter()
            .position(|s| Some(s.slot) == preferred)
            .unwrap_or(0);
        self.page = 0;
        if let Some(s) = self.current() {
            self.preview = store::inspect(dir, s.slot).ok();
        }
        Ok(())
    }
    fn current(&self) -> Option<&Slot> {
        self.slots.get(self.selected)
    }
    fn pages(&self) -> usize {
        self.preview
            .as_ref()
            .map_or(1, |p| p.files.div_ceil(COUNT).max(1))
    }
    fn full(&self) -> bool {
        self.slots.len() >= store::CAPACITY as usize
    }
    pub(super) fn compose(&self, s: &mut Sheet) {
        let [x, y, w, h] = s.work;
        let end = x + w;
        s.title(
            [x, y, w - 198, 36],
            format!(
                "{}   ·   {} / {}",
                i18n::tr(NAME),
                self.slots.len(),
                store::CAPACITY
            ),
        );
        s.btn(4216, [end - 162, y, 162, 36], "Retour");
        s.combo(
            4922,
            [x, y + 51, w - 355, 38],
            NAME,
            self.current()
                .map(label)
                .unwrap_or_else(|| i18n::text(NONE)),
        )
        .when(!self.slots.is_empty(), NONE);
        s.btn(4923, [end - 345, y + 51, 159, 38], "Actualiser");
        s.primary(4921, [end - 176, y + 51, 176, 38], "Enregistrer")
            .when(!self.full(), FULL);
        let bottom = y + h - 51;
        if let Some(p) = &self.preview {
            s.meta(
                [x, y + 98, w, 26],
                format!(
                    "{}   ·   {} / {}",
                    i18n::tr("Changements"),
                    p.changes,
                    p.files
                ),
            );
            let pitch = ((h - 274) / COUNT as i32).clamp(30, 47);
            for (i, r) in page_rows(&p.details, self.page, COUNT) {
                let top = y + 127 + i as i32 * pitch;
                let (title, color) = if !r.present {
                    ("Ajouter", SKY)
                } else if r.changed {
                    ("Remplacer", GOLD)
                } else {
                    ("Inchangé", SOFT)
                };
                s.verbatim([x + 8, top, w / 2 - 16, pitch], &r.file, 15, 400, INK);
                s.text([x + w / 2, top, w / 2 - 12, pitch], title, 14, 600, color);
                s.fill([x, top + pitch - 1, w, 1], LINE);
            }
            if self.full() && p.needs_free_slot {
                s.hint([x, bottom - 56, w, 28], FULL);
            } else if p.changes > 0 {
                s.hint(
                    [x, bottom - 83, w, 25],
                    "Ferme Prisme avant de restaurer. Les macros resteront désactivées.",
                );
                s.verbatim(
                    [x, bottom - 56, w, 28],
                    format!(
                        r".\Prisme.exe --restore-snapshot {} --confirm {}",
                        p.slot, p.code
                    ),
                    16,
                    600,
                    SKY,
                );
            } else {
                s.hint([x, bottom - 56, w, 28], "Aucune modification.");
            }
        } else {
            s.hint(
                [x, y + 117, w, 34],
                if self.slots.is_empty() { NONE } else { BAD },
            );
        }
        s.danger(4926, [x, bottom, 147, 38], "Retirer").when(
            self.current().is_some_and(|s| s.created.is_some()),
            UNAVAILABLE,
        );
        s.btn(4927, [x + 157, bottom, 196, 38], "Annuler le retrait")
            .when(
                self.retired.is_some() && !self.full(),
                if self.full() { FULL } else { UNAVAILABLE },
            );
        let layout = [452, 172, 274, 84, 174];
        pager(s, 4924, [end, bottom], layout, self.page, self.pages());
    }
}

pub(super) fn click(hwnd: HWND, d: &mut Desk, id: u32) -> Result<(), String> {
    if id == 4216 {
        d.preferences.snapshots = None;
        return Ok(());
    }
    if id == 4920 {
        let mut page = Browser::default();
        page.refresh(&studio::folder(false)?, None)?;
        d.preferences.snapshots = Some(page);
        return Ok(());
    }
    let page = d.preferences.snapshots.as_mut().ok_or(UNAVAILABLE)?;
    if matches!(id, 4924 | 4925) {
        page.page = turn_page(page.page, page.pages(), id == 4925);
        return Ok(());
    }
    let dir = studio::folder(id == 4921)?;
    let preferred = match id {
        4921 => {
            let slot = store::create(&dir).map_err(problem)?.slot;
            d.note = "Copie enregistrée.".into();
            Some(slot)
        }
        4922 => {
            let names = page.slots.iter().map(label).collect::<Vec<_>>();
            let Some(index) = native::menu(hwnd, id, &names, Some(page.selected)) else {
                return Ok(());
            };
            Some(page.slots.get(index).ok_or(UNAVAILABLE)?.slot)
        }
        4923 => page.current().map(|s| s.slot),
        4926 => {
            let slot = page.current().ok_or(UNAVAILABLE)?;
            let question = i18n::tr("Déplacer cet instantané dans la corbeille locale ?");
            if !actions::ask(hwnd, NAME, &format!("{}\n\n{question}", label(slot))) {
                return Ok(());
            }
            page.retired = Some(store::retire(&dir, slot).map_err(problem)?);
            d.note = "Emplacement libéré.".into();
            None
        }
        4927 => {
            let slot =
                store::undo(&dir, page.retired.as_ref().ok_or(UNAVAILABLE)?).map_err(problem)?;
            page.retired = None;
            Some(slot)
        }
        _ => return Err(UNAVAILABLE.into()),
    };
    page.refresh(&dir, preferred)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snapshots_show_all_reviewed_files_with_no_overlapping_buttons() {
        use std::fs;
        let mut d = Desk::new();
        d.page = 16;
        d.preferences = Settings::default();
        let v = View::default();
        let n = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir =
            std::env::temp_dir().join(format!("prisme-ui-snapshots-{}-{n}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        for (name, value) in [
            ("langue.txt", "en"),
            ("favoris.json", "[]"),
            ("favoris-signalrgb.json", "[]"),
            ("macros.json", r#"[{"rules":[]}]"#),
            ("plans.json", r#"{"version":1,"plans":[]}"#),
            (
                "collections.json",
                r#"{"version":1,"slots":[null,null,null]}"#,
            ),
        ] {
            fs::write(dir.join(name), value).unwrap();
        }
        store::create(&dir).unwrap();
        fs::write(dir.join("langue.txt"), "fr").unwrap();
        let mut browser = Browser::default();
        browser.refresh(&dir, None).unwrap();
        fs::remove_dir_all(&dir).unwrap();
        assert_eq!(browser.pages(), 2);
        assert_eq!(timestamp(0).unwrap(), "1970-01-01  00:00:00 UTC");
        assert!(timestamp(u64::MAX).is_none());
        d.preferences.snapshots = Some(browser);
        for &(code, _) in i18n::LANGUAGES {
            i18n::test_language(code);
            for size in [[MIN_W, MIN_H], [1150, 696], [1344, 836]] {
                let layout = pages::compose(&d, &v, size);
                let [x, y, w, h] = layout.work;
                for id in [4216, 4921, 4922, 4923, 4924, 4925, 4926, 4927] {
                    let ctrl = layout.control(id).unwrap();
                    let [a, b, c, e] = ctrl.pos;
                    assert!(a >= x && b >= y && a + c <= x + w && b + e <= y + h);
                    assert_eq!(ctrl.enabled, !matches!(id, 4924 | 4927));
                    for other in layout.controls.iter().filter(|ctrl| ctrl.id != id) {
                        let [l, t, u, k] = other.pos;
                        assert!(
                            a + c <= l || l + u <= a || b + e <= t || t + k <= b,
                            "{code} {id} {}",
                            other.id
                        );
                    }
                }
                assert!(layout.marks.iter().any(|m|matches!(m,Mark::Text(_,s,..) if s.contains("--restore-snapshot 1 --confirm "))));
            }
        }
        i18n::test_language("en");
        fields::click(null_mut(), &mut d, &v, 4925).unwrap();
        let layout = pages::compose(&d, &v, [MIN_W, MIN_H]);
        assert!(!layout.control(4925).unwrap().enabled);
        assert!(layout.control(4924).unwrap().enabled);
        assert!(
            layout
                .marks
                .iter()
                .any(|m| matches!(m,Mark::Text(_,s,..) if s=="favoris-signalrgb.json"))
        );
        fields::click(null_mut(), &mut d, &v, 4216).unwrap();
        assert!(d.preferences.snapshots.is_none());
    }
}
