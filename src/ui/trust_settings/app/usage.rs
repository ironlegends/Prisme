//! Qui utilise le PC, pour l’app du téléphone : la liste, le détail et les icônes.
//! Lecture seule. La ligne de commande n’est pas lue, et rien de ceci n’est enregistré.
use super::*;
use crate::monitor::{
    Metrics,
    apps::{
        App, Facts, Kind as Group, Measure, Origin, Process,
        account::{self, Account},
        file::{ICON, Signature},
    },
};

/// Un instant figé sur le téléphone reste lisible tant qu’il est dans les 90 derniers relevés.
fn moment(d: &Desk, at: Option<u64>) -> Option<&Metrics> {
    match at {
        Some(_) => d.history.iter().find(|m| m.sampled_at == at),
        None => dashboard::latest(d, dashboard::now()),
    }
}

/// Le nom à mettre sous chaque mesure de l’onglet Système.
pub(super) fn top(m: Option<&Metrics>) -> Value {
    let Some(r) = m.and_then(|m| m.apps.as_deref()) else {
        return Value::Null;
    };
    let first = |k| {
        r.first(k)
            .map(|a| json!({"id":a.id,"n":instruments::app_name(a)}))
    };
    json!({"apps":r.apps.len(),"processes":r.processes.len(),"cpu":first(Measure::Cpu),
        "ram":first(Measure::Ram),"gpu":first(Measure::Gpu),"vram":first(Measure::Vram)})
}

pub(super) fn list(
    d: &Desk,
    sort: Measure,
    group: Option<Group>,
    at: Option<u64>,
    all: bool,
) -> Value {
    let level = |m: &Metrics| match sort {
        Measure::Cpu => m.cpu_pct,
        Measure::Ram => m.ram_pct,
        Measure::Gpu => m.gpu_pct,
        Measure::Vram => m.vram_pct,
        Measure::Io => None,
    };
    let curve: Vec<_> = d
        .history
        .iter()
        .map(|m| json!([m.sampled_at, level(m)]))
        .collect();
    let mut data = json!({"at":at,"now":d.last_sample,"curve":curve});
    if let Some((m, r)) = moment(d, at).and_then(|m| Some((m, m.apps.as_deref()?))) {
        let ranked = r.ranked(sort, group);
        // L’écran montre une vingtaine de lignes : le reste ne part que sur demande.
        let shown = if all {
            ranked.len()
        } else {
            20.min(ranked.len())
        };
        let rows: Vec<_> = ranked[..shown].iter().map(|a| row(a)).collect();
        let spare = m
            .used_mib
            .zip(r.total(Measure::Ram))
            .map(|(used, sum)| used.saturating_sub(sum >> 10));
        data["apps"] = json!(rows);
        data["count"] = json!(ranked.len());
        data["total"] = json!({"pct":level(m),"io":r.total(Measure::Io),"shared":spare,
            "used":if sort == Measure::Vram { m.vram_used_mib } else { m.used_mib },
            "of":if sort == Measure::Vram { m.vram_total_mib } else { m.total_mib }});
    }
    data
}

fn row(a: &App) -> Value {
    json!({"id":a.id,"n":instruments::app_name(a),"p":a.main.file.publisher,"k":a.kind,
        "c":a.processes,"v":a.uses})
}

pub(super) fn detail(d: &Desk, id: u32, process: Option<u32>, at: Option<u64>) -> Value {
    let m = moment(d, at);
    let found = m
        .and_then(|m| m.apps.as_deref())
        .and_then(|r| Some((r.app(id)?, r.of(id, Measure::Cpu))));
    let Some((app, members)) = found else {
        return json!({"app":null,"at":at,"now":d.last_sample});
    };
    let chosen = process.map(|pid| members.iter().find(|p| p.facts.pid == pid).map(|p| one(p)));
    let list: Vec<_> = members
        .iter()
        .map(|p| {
            json!({"pid":p.facts.pid,"f":p.facts.file.image,"v":p.uses,"w":p.window,
                "s":p.facts.services})
        })
        .collect();
    let user = account::of(&app.main).map(|a| match a {
        Account::Mine => "mine",
        Account::System => "system",
        Account::Other => "other",
    });
    let (state, by) = match app.main.file.signature() {
        None => ("checking", None),
        Some(Signature::Valid(who)) => ("valid", Some(who)),
        Some(Signature::Invalid) => ("invalid", None),
        Some(Signature::Missing) => ("missing", None),
        Some(Signature::Unknown) => ("unknown", None),
    };
    let mut about = row(app);
    about["from"] = facts(&app.main);
    about["account"] = json!(user);
    about["signature"] = json!({"state":state,"by":by});
    about["processes"] = json!(list);
    about["process"] = json!(chosen);
    json!({"app":about,"at":at,"now":d.last_sample})
}
fn one(p: &Process) -> Value {
    json!({"pid":p.facts.pid,"f":p.facts.file.image,"v":p.uses,"w":p.window,"t":p.threads,
        "s":p.facts.services,"from":facts(&p.facts)})
}
fn facts(f: &Facts) -> Value {
    let is_desktop = |image: &str| image.eq_ignore_ascii_case("explorer.exe");
    let by = match &f.origin {
        Origin::Kernel => json!({"kind":"boot"}),
        Origin::Closed if is_desktop(&f.file.image) => json!({"kind":"login"}),
        Origin::Closed => json!({"kind":"closed"}),
        Origin::Program(by, pid) => json!({"pid":pid,"kind":if is_desktop(&by.image) {
                "desktop"
            } else if by.windows {
                "windows"
            } else {
                "program"
            },"n":&*by.name,"f":by.image}),
    };
    // Heure Unix en millisecondes : le téléphone l’écrit dans sa langue et son fuseau.
    let since = (f.created / 10_000).checked_sub(11_644_473_600_000);
    json!({"by":by,"since":since,"path":f.file.path})
}

/// Rouge, vert, bleu, opacité, en 48 × 48. Une icône pas encore lue est simplement absente.
pub(super) fn icons(d: &Desk, wanted: &[u32]) -> Option<Value> {
    if wanted.len() > 12 {
        return None;
    }
    let r = moment(d, None)?.apps.as_deref()?;
    let mut found = serde_json::Map::new();
    for app in wanted.iter().filter_map(|id| r.app(*id)) {
        if !app.main.file.drawn() {
            continue;
        }
        let picture = app.main.file.icon().map(|px| {
            let plain: Vec<u8> = px
                .as_chunks::<4>()
                .0
                .iter()
                .flat_map(|p| {
                    let a = u32::from(p[3]).max(1);
                    let c = |v: u8| (u32::from(v) * 255 / a).min(255) as u8;
                    [c(p[2]), c(p[1]), c(p[0]), p[3]]
                })
                .collect();
            STANDARD.encode(plain)
        });
        found.insert(app.id.to_string(), json!(picture));
    }
    Some(json!({"side":ICON,"icons":found}))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::monitor::apps::fictive;

    #[test]
    fn a_phone_reads_who_uses_the_pc_now_and_at_a_past_instant() {
        let mut d = Desk::new();
        let now = dashboard::now();
        d.last_sample = Some(now);
        for age in [9, 0] {
            d.history.push_back(Metrics {
                sampled_at: Some(now - age),
                cpu_pct: Some(50 - age as u32),
                used_mib: Some(8_000),
                apps: Some(fictive(age as u32 * 100)),
                ..Default::default()
            });
        }
        let act = |d: &mut Desk, action: &str| {
            let action = serde_json::from_str(action).unwrap();
            run(null_mut(), d, &View::default(), action, false, true).unwrap()
        };
        assert_eq!(
            act(&mut d, r#"{"kind":"system"}"#)["top"]["gpu"]["n"],
            "Rendu 3D"
        );
        let live = act(&mut d, r#"{"kind":"apps","sort":"cpu","group":"open"}"#);
        assert_eq!(
            (&live["count"], &live["apps"][0]["v"][0]),
            (&json!(2), &json!(330))
        );
        let then = now - 9;
        let past = format!(r#"{{"kind":"apps","sort":"cpu","at":{then}}}"#);
        let past = act(&mut d, &past);
        assert_eq!(past["apps"][0]["v"][0], 510);
        assert_eq!(past["curve"][0], json!([then, 41]));
        // Un instant sorti de la courbe ne se remplace pas par le présent.
        let gone = act(&mut d, r#"{"kind":"apps","sort":"cpu","at":5}"#);
        assert!(gone["apps"].is_null());

        let one = act(&mut d, r#"{"kind":"app","id":1,"process":101}"#);
        let app = &one["app"];
        assert_eq!(app["process"]["f"], "calcul.exe");
        assert_eq!(app["from"]["by"]["kind"], "closed");
        assert_eq!(app["from"]["path"], "C:\\Atelier\\rendu.exe");
        assert_eq!(app["processes"].as_array().unwrap().len(), 2);
        assert!(act(&mut d, r#"{"kind":"app","id":99}"#)["app"].is_null());
        for refused in [
            r#"{"kind":"app","id":1,"close":true}"#,
            r#"{"kind":"apps","sort":"command"}"#,
        ] {
            assert!(serde_json::from_str::<Do>(refused).is_err());
        }
        assert!(icons(&d, &[1; 13]).is_none());
    }
}
