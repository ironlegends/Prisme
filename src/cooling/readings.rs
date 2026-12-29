//! Télémétrie locale en lecture seule.
mod hwinfo;

use serde::Deserialize;
use std::{
    collections::BTreeSet,
    fmt,
    path::Path,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

const LIMIT: usize = 64 * 1024;
const MAX_AGE: Duration = Duration::from_secs(3);
const MAX_FANS: usize = 128;
pub(super) const MAX_RPM: u32 = 30_000;
const MAX_TEMP: u32 = 150;

/// Read only a file explicitly selected for preview. Its modification time
/// cannot establish the age or provenance of a physical measurement.
pub(crate) fn file_sensor(path: &Path) -> Option<f64> {
    let (bytes, fresh) =
        crate::local_file::read_observed(path, ".sensor", 256, Some(MAX_AGE)).ok()??;
    let line = std::str::from_utf8(bytes.split(|&b| b == b'\n').next()?).ok()?;
    let c: f64 = line.trim_start_matches('\u{feff}').trim().parse().ok()?;
    (fresh && (-273.15..=f64::from(MAX_TEMP)).contains(&c)).then_some(c)
}

#[derive(Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Role {
    Cpu,
    Case,
    Pump,
}

#[derive(Clone)]
pub(crate) struct Fan {
    pub id: Option<[u32; 3]>,
    pub label: String,
    pub rpm: u32,
    role: Option<Role>,
}

#[derive(Clone)]
pub(crate) struct Board {
    unix_s: u64,
    pub cpu_temp_c: Option<u32>,
    pub fans: Vec<Fan>,
    pub source: &'static str,
}

// Ne pas inclure les identifiants et les noms personnalisés dans les diagnostics.
impl fmt::Debug for Board {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Board")
            .field("source", &self.source)
            .field("count", &self.fans.len())
            .finish()
    }
}

impl Board {
    pub fn fresh(&self, now: u64) -> bool {
        fresh(self.unix_s, now)
    }
    pub fn rpm(&self, role: Role) -> Option<u32> {
        let mut values = self
            .fans
            .iter()
            .filter(|r| r.role == Some(role))
            .map(|r| r.rpm);
        if role == Role::Case {
            return values.max();
        }
        let value = values.next()?;
        values.next().is_none().then_some(value)
    }
    // Rôles du tableau de bord uniquement, sans identifiant ni attribution matérielle.
    pub(super) fn rpm_summary(&self) -> serde_json::Value {
        serde_json::json!({
            "cpu_fan": self.rpm(Role::Cpu),
            "case_max": self.rpm(Role::Case),
            "pump": self.rpm(Role::Pump)
        })
    }
    pub fn paired(&self, id: &str) -> Option<u32> {
        self.fans
            .iter()
            .find(|r| r.id.is_none() && r.label == id)
            .map(|r| r.rpm)
    }
}

fn fresh(unix_s: u64, now: u64) -> bool {
    unix_s > 0
        && now
            .checked_sub(unix_s)
            .is_some_and(|age| age <= MAX_AGE.as_secs())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Feed {
    unix_s: u64,
    cpu_temp_c: Option<u32>,
    #[serde(default)]
    fans: Vec<Reading>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Reading {
    id: String,
    role: Option<Role>,
    rpm: u32,
}

#[cfg(test)]
pub(crate) fn decode(bytes: &[u8], now: u64) -> Option<Board> {
    parse(bytes).filter(|b| b.fresh(now))
}

fn parse(bytes: &[u8]) -> Option<Board> {
    if bytes.len() > LIMIT {
        return None;
    }
    let data: Feed = serde_json::from_slice(bytes).ok()?;
    let mut ids = BTreeSet::new();
    if data.unix_s == 0
        || data.cpu_temp_c.is_some_and(|temp| temp > MAX_TEMP)
        || data.cpu_temp_c.is_none() && data.fans.is_empty()
        || data.fans.len() > MAX_FANS
        || data.fans.iter().any(|r| {
            r.id.trim().is_empty()
                || r.id.contains(char::is_control)
                || r.id.len() > 1024
                || !ids.insert(&r.id)
                || r.rpm > MAX_RPM
        })
    {
        return None;
    }
    Some(Board {
        unix_s: data.unix_s,
        cpu_temp_c: data.cpu_temp_c,
        fans: data
            .fans
            .into_iter()
            .map(|r| Fan {
                id: None,
                label: r.id,
                rpm: r.rpm,
                role: r.role,
            })
            .collect(),
        source: "JSON",
    })
}

pub(crate) fn shared(now: u64) -> Option<Board> {
    // Aucun accès aux capteurs de l’hôte depuis le laboratoire graphique.
    if cfg!(any(test, feature = "studio-lab")) {
        None
    } else {
        hwinfo::sample(now)
    }
}

pub(crate) fn unix_now() -> Option<u64> {
    Some(SystemTime::now().duration_since(UNIX_EPOCH).ok()?.as_secs())
}

pub(crate) fn sample() -> Option<Board> {
    let now = unix_now()?;
    #[cfg(all(
        prisme_cooling,
        not(any(prisme_cooling_trial, test, feature = "studio-lab"))
    ))]
    if let Some(s) = super::replay::direct::run::owner::live(now) {
        return Some(owned(s.unix_s, s.frame));
    }
    shared(now).or_else(|| {
        let (board, fresh) = published(now).ok()??;
        fresh.then_some(board)
    })
}

#[cfg(any(
    test,
    all(prisme_cooling, not(any(prisme_cooling_trial, feature = "studio-lab")))
))]
pub(crate) fn owned(unix_s: u64, f: super::replay::direct::Frame) -> Board {
    let roles = [Role::Case, Role::Case, Role::Cpu, Role::Pump];
    let fans = super::replay::direct::HEADERS
        .into_iter()
        .enumerate()
        .map(|(i, n)| Fan {
            id: None,
            label: format!("/lpc/nct6796dr/fan/{n}"),
            rpm: f.rpm[i].into(),
            role: Some(roles[i]),
        })
        .collect();
    Board {
        unix_s,
        cpu_temp_c: Some(f.cpu.into()),
        fans,
        source: "Prisme",
    }
}

pub(super) type Published = Result<Option<(Board, bool)>, ()>;

pub(super) fn published(now: u64) -> Published {
    published_at(Path::new(&std::env::var_os("LOCALAPPDATA").ok_or(())?), now)
}

pub(super) fn observe(bytes: &[u8], fresh_file: bool, now: u64) -> Result<(Board, bool), ()> {
    let board = parse(bytes).filter(|b| b.unix_s <= now).ok_or(())?;
    let fresh = fresh_file && board.fresh(now);
    Ok((board, fresh))
}

fn published_at(root: &Path, now: u64) -> Published {
    let path = root
        .join("Prisme")
        .join("Ventilation")
        .join("sensors-v1.json");
    crate::local_file::read_observed(&path, ".json", LIMIT as u64, Some(MAX_AGE))?
        .map(|(bytes, fresh_file)| observe(&bytes, fresh_file, now))
        .transpose()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn samples_only_an_existing_fresh_local_file_and_leaves_it_untouched() {
        use std::fs;
        let root = std::env::temp_dir().join(format!("prisme-telemetry-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        assert!(matches!(published_at(&root, 100), Ok(None)));
        assert!(fs::read_dir(&root).unwrap().next().is_none());
        let folder = root.join("Prisme").join("Ventilation");
        fs::create_dir_all(&folder).unwrap();
        let path = folder.join("sensors-v1.json");
        let bytes =
            br#"{"unix_s":100,"cpu_temp_c":44,"fans":[{"id":"pump","role":"pump","rpm":1984}]}"#;
        fs::write(&path, bytes).unwrap();
        let (board, fresh) = published_at(&root, 101).unwrap().unwrap();
        assert!(fresh && board.rpm(Role::Pump) == Some(1984));
        assert!(matches!(published_at(&root, 104), Ok(Some((_, false)))));
        assert!(published_at(&root, 99).is_err());
        assert!(published_at(&root.join("Prisme").join(".."), 101).is_err());
        let writing = fs::OpenOptions::new().write(true).open(&path).unwrap();
        assert!(published_at(&root, 101).is_err(), "publisher still writing");
        writing
            .set_times(
                fs::FileTimes::new().set_modified(SystemTime::now() - Duration::from_secs(30)),
            )
            .unwrap();
        drop(writing);
        assert!(
            matches!(published_at(&root, 101), Ok(Some((_, false)))),
            "old file with fresh-looking contents"
        );
        assert_eq!(fs::read(&path).unwrap(), bytes);
        fs::remove_file(path).unwrap();
        fs::remove_dir(folder).unwrap();
        fs::remove_dir(root.join("Prisme")).unwrap();
        fs::remove_dir(root).unwrap();
    }

    #[test]
    fn accepts_fresh_tachometers_only_and_does_not_turn_missing_into_zero() {
        let mut input = json!({"unix_s":91, "cpu_temp_c":54, "fans":[
            {"id":"/lpc/test/fan/0","rpm":0,"role":"cpu"},
            {"id":"/lpc/test/fan/1","rpm":810,"role":"case"},
            {"id":"/lpc/test/fan/2","rpm":620,"role":"case"}
        ]});
        let parse = |now, v: &serde_json::Value| decode(v.to_string().as_bytes(), now);
        let board = parse(94, &input).unwrap();
        assert_eq!(board.cpu_temp_c, Some(54));
        assert_eq!(board.rpm(Role::Cpu), Some(0));
        assert_eq!(board.rpm(Role::Case), Some(810));
        assert_eq!(board.rpm(Role::Pump), None);
        assert_eq!(board.paired("/lpc/test/fan/2"), Some(620));
        assert_eq!(board.paired("/lpc/test/fan/7"), None);
        assert!(parse(95, &input).is_none() && parse(90, &input).is_none());
        input["fans"][2]["id"] = json!("/lpc/test/fan/0");
        assert!(parse(91, &input).is_none());
        input["fans"][2]["id"] = json!("/lpc/test/fan/2");
        input["fans"][2]["role"] = json!("cpu");
        assert_eq!(parse(91, &input).unwrap().rpm(Role::Cpu), None);
        input["fans"][2]["rpm"] = json!(30001);
        assert!(parse(91, &input).is_none());
    }

    #[test]
    fn malformed_samples_and_action_fields_are_rejected() {
        for input in [
            json!({"unix_s":1,"cpu_temp_c":201}),
            json!({"unix_s":1,"cpu_temp_c":0,"file":"x"}),
            json!({"unix_s":1,"fans":[{"id":"/lpc/x/fan/1","role":"pump","rpm":100,"pwm":70}]}),
            json!({"unix_s":1,"fans":[{"id":"","rpm":0,"role":"case"}]}),
            json!({"unix_s":1,"fans":[]}),
            json!({"unix_s":1,"fans":[{"id":"f","role":"case","rpm":-5}]}),
        ] {
            assert!(decode(input.to_string().as_bytes(), 1).is_none());
        }
    }
}
