//! Brouillons chiffrés. Aucun fichier ou chemin du profil importé n’est une destination.
use super::*;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

const BAD: &str = "Simulation indisponible.";
const STALE: &str = "La simulation enregistrée ne correspond plus aux courbes.";
type Digest = [u8; 32];

fn digest(value: &impl Serialize) -> Result<Digest, String> {
    use windows_sys::Win32::Security::Cryptography::{BCRYPT_SHA256_ALG_HANDLE, BCryptHash};
    let bytes = serde_json::to_vec(value).map_err(|_| BAD)?;
    let mut output = [0; 32];
    // SAFETY: buffers vivants le temps de l’appel, taille de l’entrée vérifiée.
    let status = unsafe {
        BCryptHash(
            BCRYPT_SHA256_ALG_HANDLE,
            std::ptr::null(),
            0,
            bytes.as_ptr(),
            bytes.len().try_into().map_err(|_| BAD)?,
            output.as_mut_ptr(),
            32,
        )
    };
    reject_if(status != 0, BAD)?;
    Ok(output)
}

#[derive(Default)]
pub(in crate::ui) struct Plans {
    entries: Vec<Saved>,
    visited: BTreeSet<usize>,
    baseline: BTreeMap<(usize, usize), Simulation>,
    broken: bool,
}
#[derive(Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct Saved {
    profile: Digest,
    source: Digest,
    drafts: BTreeMap<usize, Simulation>,
}

impl Simulation {
    pub(in crate::ui::instruments::cooling) fn uses(&self, slot: usize) -> bool {
        self.local_refs().any(|id| id == slot)
    }

    fn local_refs(&self) -> impl Iterator<Item = usize> {
        self.local.into_iter().chain(
            self.extra
                .into_iter()
                .chain([self.second])
                .flatten()
                .filter_map(|r| match r {
                    CurveRef::Local(id) => Some(id),
                    _ => None,
                }),
        )
    }

    fn valid(&self) -> bool {
        let r = self.response;
        self.values
            .iter()
            .zip(INPUTS)
            .all(|(value, (_, _, min, max))| (min..=max).contains(value))
            && self.values[8] <= self.values[9]
            && self.program.valid()
            && (self.mix == Mix::Single || self.program.shape == Shape::Graph)
            && [self.temp_b, r.previous]
                .into_iter()
                .all(|v| (0..=120).contains(&v))
            && (1..=120).contains(&r.seconds)
            && [r.up, r.down].into_iter().all(|v| (0..=30).contains(&v))
            && [r.rise, r.fall].into_iter().all(|v| (0..=120).contains(&v))
            && self
                .custom
                .is_none_or(|[lo, hi]| 0 <= lo && lo < hi && hi <= 30000)
            && !(self.local.is_some() && self.curve.is_some())
    }
}

impl Saved {
    fn fingerprint(
        data: &Cooling,
        book: &local::Catalog,
        drafts: &BTreeMap<usize, Simulation>,
    ) -> Result<Digest, String> {
        let mut slots = BTreeMap::new();
        let mut probes = BTreeSet::new();
        for (&channel, sim) in drafts {
            let unusable = |r: CurveRef| !r.usable(data, book);
            let invalid_active_mix = !sim.manual
                && sim.mix.dual()
                && [sim.first(), sim.second]
                    .into_iter()
                    .any(|r| r.is_none_or(unusable));
            if channel >= data.channels.len()
                || !sim.valid()
                || sim.probe.is_some_and(|id| !probes.insert(id))
                || sim.curve.is_some_and(|id| id >= data.curves.len())
                || matches!(sim.second,Some(CurveRef::Imported(id)) if id>=data.curves.len())
                || invalid_active_mix
                || sim.extra.into_iter().flatten().any(unusable)
                || sim
                    .leader
                    .is_some_and(|i| i == channel || i >= data.channels.len())
            {
                return Err(BAD.into());
            }
            if sim.mix == Mix::Follow {
                let id = sim.leader.ok_or(BAD)?;
                reject_if(drafts.get(&id).is_some_and(|s| s.mix == Mix::Follow), BAD)?;
            }
            for id in sim.local_refs() {
                slots.insert(id, book.get(id).ok_or(BAD)?);
            }
        }
        digest(&(&data.settings, slots))
    }

    fn capture(p: &Cooler) -> Result<Self, String> {
        let data = p.data.as_ref().ok_or(BAD)?;
        let drafts = p
            .drafts
            .iter()
            .filter_map(|(&(profile, channel), s)| {
                (profile == data.selected).then_some((channel, *s))
            })
            .collect();
        let source = Self::fingerprint(data, &p.local.catalog, &drafts)?;
        let profile = digest(data.profiles.get(data.selected).ok_or(BAD)?)?;
        Ok(Self {
            profile,
            source,
            drafts,
        })
    }
}

fn read(dir: &Path) -> Result<Vec<Saved>, String> {
    let Some(raw) = cooling::read_trials(dir)? else {
        return Ok(vec![]);
    };
    let entries: Vec<Saved> = serde_json::from_slice(&raw).map_err(|_| BAD)?;
    let mut keys = BTreeSet::new();
    if entries.len() > 256
        || entries.iter().any(|e| {
            !keys.insert(e.profile)
                || e.drafts.len() > 512
                || e.drafts.iter().any(|(&id, s)| id >= 512 || !s.valid())
        })
    {
        return Err(BAD.into());
    }
    Ok(entries)
}

impl Plans {
    fn load(dir: &Path) -> Self {
        let entries = read(dir);
        Self {
            broken: entries.is_err(),
            entries: entries.unwrap_or_default(),
            ..Self::default()
        }
    }
    pub(in crate::ui) fn read() -> Self {
        match studio::folder(false) {
            Ok(dir) => Self::load(&dir),
            Err(_) => Self {
                broken: true,
                ..Self::default()
            },
        }
    }
}

impl Cooler {
    pub(in crate::ui) fn simulations_changed(&self) -> bool {
        !self.data.as_ref().is_some_and(|data| data.demo) && self.drafts != self.plans.baseline
    }

    pub(in crate::ui) fn restore_simulations(&mut self) {
        let Some(data) = self.data.as_ref().filter(|data| !data.demo) else {
            return;
        };
        if matches!(self.issue.as_str(), BAD | STALE) {
            self.issue = data.notice.clone();
        }
        if self.plans.broken {
            if self.issue.is_empty() {
                self.issue = BAD.into();
            }
            return;
        }
        if !self.plans.visited.insert(data.selected) {
            return;
        }
        let Some(saved) = data
            .profiles
            .get(data.selected)
            .and_then(|s| digest(s).ok())
            .and_then(|profile| self.plans.entries.iter().find(|e| e.profile == profile))
        else {
            return;
        };
        if Saved::fingerprint(data, &self.local.catalog, &saved.drafts) != Ok(saved.source) {
            if self.issue.is_empty() {
                self.issue = STALE.into();
            }
            return;
        }
        for (&i, &v) in &saved.drafts {
            self.drafts.insert((data.selected, i), v);
            self.plans.baseline.insert((data.selected, i), v);
        }
    }

    pub(super) fn save_simulations(&mut self, dir: &Path) -> Result<(), String> {
        if self.data.as_ref().is_some_and(|data| data.demo)
            || self.plans.broken
            || read(dir).map_err(|_| BAD)? != self.plans.entries
        {
            return Err(BAD.into());
        }
        let selected = self.data.as_ref().ok_or(BAD)?.selected;
        let next = Saved::capture(self)?;
        let mut entries = self
            .plans
            .entries
            .iter()
            .filter(|e| e.profile != next.profile)
            .collect::<Vec<_>>();
        if !next.drafts.is_empty() {
            entries.push(&next);
        }
        reject_if(entries.len() > 256, BAD)?;
        let raw = serde_json::to_vec(&entries).map_err(|_| BAD)?;
        cooling::write_trials(dir, &raw).map_err(|_| BAD)?;
        self.plans
            .baseline
            .retain(|&(profile, _), _| profile != selected);
        self.plans
            .baseline
            .extend(next.drafts.iter().map(|(&i, &v)| ((selected, i), v)));
        self.plans.entries.retain(|e| e.profile != next.profile);
        if !next.drafts.is_empty() {
            self.plans.entries.push(next);
        }
        if self.issue == STALE {
            self.issue.clear();
        }
        Ok(())
    }
}

#[cfg(test)]
mod cooling_tests {
    use super::*;

    fn fixture() -> Cooler {
        let mut p = Cooler {
            data: Some(Cooling {
                profiles: vec!["Private.json".into()],
                settings: serde_json::json!({"private":"example"}),
                channels: vec![crate::cooling::Channel::default(); 3],
                ..Default::default()
            }),
            ..Default::default()
        };
        let mut s = Simulation::from_control(p.data.as_ref().unwrap(), 0);
        s.manual = true;
        s.values[0] = 74;
        s.probe = Some([2, 1, 81]);
        s.response.rise = 7;
        s.custom = Some([310, 1610]);
        p.drafts.insert((0, 0), s);
        p
    }

    #[test]
    fn cooling_defaults_keep_v1_plans_and_invalid_programs_cannot_replace_them() {
        let mut p = fixture();
        let mut legacy = serde_json::to_value(p.drafts[&(0, 0)]).unwrap();
        legacy.as_object_mut().unwrap().remove("program");
        let loaded: Simulation = serde_json::from_value(legacy).unwrap();
        assert!(loaded == p.drafts[&(0, 0)]);
        for bad in [
            Program {
                window: 91,
                ..Default::default()
            },
            Program {
                idle: 75,
                load: 75,
                ..Default::default()
            },
            Program {
                high_rpm: 30001,
                ..Default::default()
            },
            Program {
                sync_offset: -101,
                ..Default::default()
            },
        ] {
            p.drafts.get_mut(&(0, 0)).unwrap().program = bad;
            assert!(Saved::capture(&p).is_err());
        }
    }

    #[test]
    fn private_roundtrip_follows_the_same_profile_across_reordering_but_not_new_content() {
        let dir = std::env::temp_dir().join(format!("prisme-plan-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let mut p = fixture();
        p.drafts.get_mut(&(0, 0)).unwrap().program = Program {
            shape: Shape::Auto,
            idle: 33,
            load: 72,
            interval: 7,
            wave: Wave::Pulse,
            window: 5,
            rpm: true,
            high_rpm: 1550,
            ..Default::default()
        };
        assert!(p.simulations_changed());
        p.save_simulations(&dir).unwrap();
        assert!(!p.simulations_changed());
        let files = std::fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().path())
            .collect::<Vec<_>>();
        assert_eq!(files.len(), 1);
        let bytes = std::fs::read(&files[0]).unwrap();
        assert!(!bytes.windows(5).any(|v| v == b"probe"));
        let mut q = fixture();
        q.drafts.clear();
        let data = q.data.as_mut().unwrap();
        data.profiles.insert(0, "Another.json".into());
        data.selected = 1;
        q.plans = Plans::load(&dir);
        q.restore_simulations();
        assert!(q.drafts.get(&(1, 0)) == p.drafts.get(&(0, 0)));
        q.drafts.clear();
        q.restore_simulations();
        assert!(q.drafts.is_empty());
        q.data.as_mut().unwrap().settings["private"] = serde_json::json!("changed");
        q.plans = Plans::load(&dir);
        q.restore_simulations();
        assert!(q.drafts.is_empty());
        std::fs::write(&files[0], b"broken").unwrap();
        assert!(p.save_simulations(&dir).is_err());
        assert_eq!(std::fs::read(&files[0]).unwrap(), b"broken");
        std::fs::remove_file(&files[0]).unwrap();
        std::fs::remove_dir(&dir).unwrap();
    }
    #[test]
    fn prompts_only_for_unsaved_changes_including_resets_from_another_profile() {
        let mut p = fixture();
        let saved = Saved::capture(&p).unwrap();
        p.drafts.clear();
        p.plans.entries.push(saved);
        p.restore_simulations();
        assert!(!p.simulations_changed());
        let key = (0, 0);
        let saved = p.drafts.remove(&key).unwrap();
        assert!(p.simulations_changed());
        let data = p.data.as_mut().unwrap();
        data.profiles.push("Another.json".into());
        data.selected = 1;
        p.restore_simulations();
        assert!(p.simulations_changed());
        p.drafts.insert(key, saved);
        assert!(!p.simulations_changed());
        p.drafts.insert((1, 0), saved);
        assert!(p.simulations_changed());
    }
    #[test]
    fn rejects_duplicate_bindings_and_chains_even_when_the_leader_temporarily_uses_manual_mode() {
        let mut p = fixture();
        let mut first = p.drafts[&(0, 0)];
        let mut peer = first;
        p.drafts.insert((0, 1), peer);
        assert!(Saved::capture(&p).is_err());
        peer.probe = None;
        peer.mix = Mix::Follow;
        peer.manual = false;
        peer.leader = Some(0);
        p.drafts.insert((0, 1), peer);
        assert!(Saved::capture(&p).is_ok());
        first.mix = Mix::Follow;
        first.leader = Some(1);
        p.drafts.insert((0, 0), first);
        assert!(Saved::capture(&p).is_err());
        first.leader = Some(2);
        p.drafts.insert((0, 0), first);
        assert!(Saved::capture(&p).is_err());
    }

    #[test]
    fn saved_mix_is_invalidated_if_a_referenced_personal_curve_is_replaced() {
        let mut p = fixture();
        let mut s = p.drafts[&(0, 0)];
        s.manual = false;
        s.mix = Mix::Max;
        s.local = Some(0);
        s.second = Some(CurveRef::Local(1));
        p.drafts.insert((0, 0), s);
        let mut slots = vec![None; 16];
        slots[0] = Some([[40, 15], [80, 90]]);
        slots[1] = Some([[40, 25], [80, 85]]);
        let catalog = |v: &[_]| serde_json::from_value(serde_json::json!({"slots":v})).unwrap();
        p.local.catalog = catalog(&slots);
        let a = Saved::capture(&p).unwrap();
        slots[2] = Some([[30, 15], [80, 70]]);
        p.local.catalog = catalog(&slots);
        assert_eq!(Saved::capture(&p).unwrap().source, a.source);
        slots[1] = slots[2];
        p.local.catalog = catalog(&slots);
        assert_ne!(Saved::capture(&p).unwrap().source, a.source);
        s.extra[0] = Some(CurveRef::Local(2));
        p.drafts.insert((0, 0), s);
        let with_extra = Saved::capture(&p).unwrap();
        slots[2] = Some([[30, 20], [80, 70]]);
        p.local.catalog = catalog(&slots);
        assert_ne!(Saved::capture(&p).unwrap().source, with_extra.source);
        slots[2] = None;
        p.local.catalog = catalog(&slots);
        assert!(Saved::capture(&p).is_err());

        s.extra[0] = None;
        let data = p.data.as_mut().unwrap();
        data.curves.push(crate::cooling::Curve {
            name: "Composite".into(),
            points: vec![[40., 20.], [80., 95.]],
        });
        data.settings[ROOT] = serde_json::json!({
            "FanCurves": [{"Name":"Composite", "SelectedFanCurves":[{"Name":"Composite"}]}]
        });
        for slot in 0..3 {
            let mut invalid = s;
            match slot {
                0 => {
                    invalid.local = None;
                    invalid.curve = Some(0);
                }
                1 => invalid.second = Some(CurveRef::Imported(0)),
                _ => invalid.second = None,
            }
            p.drafts.insert((0, 0), invalid);
            assert!(Saved::capture(&p).is_err(), "invalid A/B mix input {slot}");
        }
        p.drafts.insert((0, 0), s);
        assert!(Saved::capture(&p).is_ok());
    }

    #[test]
    fn rejects_unbounded_or_dangling_saved_adjustments() {
        let mut p = fixture();
        let mut s = p.drafts[&(0, 0)];
        for (id, value) in [(8, 101), (1, 121), (7, -101)] {
            let mut changed = s;
            changed.values[id] = value;
            p.drafts.insert((0, 0), changed);
            assert!(Saved::capture(&p).is_err());
        }
        s.custom = Some([900, 800]);
        p.drafts.insert((0, 0), s);
        assert!(Saved::capture(&p).is_err());
        s.custom = None;
        s.local = Some(9);
        p.drafts.insert((0, 0), s);
        assert!(Saved::capture(&p).is_err());
    }
}
