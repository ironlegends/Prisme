//! Le détail d’une application ou d’un de ses processus : d’où il vient, sans jamais sa ligne de commande.
use super::*;
use crate::monitor::apps::{
    Facts, Origin, Process, Uses,
    account::{self, Account},
    file::Signature,
};
use windows_sys::Win32::{
    Foundation::{FILETIME, SYSTEMTIME},
    Globalization::{DATE_SHORTDATE, GetDateFormatEx, GetTimeFormatEx, TIME_NOSECONDS},
    System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime},
};

const UNKNOWN: &str = "Non disponible";

/// Intitulé, valeur, et une seconde ligne pour le dossier.
type Fact = (&'static str, String, Option<String>);

pub(super) fn compose(s: &mut Sheet, p: &Panel, r: &Reading, app: &App, a: Area) {
    let [x, y, w, _] = a;
    let members = r.of(app.id, Measure::Cpu);
    let process = p
        .process
        .and_then(|pid| members.iter().find(|q| q.facts.pid == pid));
    let side = if p.full { 0 } else { 84 };
    let (title, detail) = match process {
        Some(q) => (q.facts.file.image.clone(), name(app)),
        None => {
            let kind = match app.kind {
                Group::Open => "Application ouverte",
                Group::Background => "En arrière-plan",
                Group::Windows => "Partie de Windows",
            };
            (name(app), format!("{} · {}", publisher(app), tr(kind)))
        }
    };
    let head = Line {
        detail,
        back: true,
        ..Line::new(app)
    };
    s.add(
        6610,
        [x + 8, y + 7, w - 16 - side, 40],
        title,
        Kind::Usage(head.into()),
    );
    if side > 0 {
        hold_button(s, p, [x + w - 86, y + 11, 76, 30]);
    }
    let uses = process.map_or(&app.uses, |q| &q.uses);
    values(s, [x + 14, y + 53, w - 28, 40], uses);
    if let Some(q) = process {
        return facts(s, [x + 14, y + 104, w - 28, 0], of_process(q));
    }
    let count = format!("{} processus", app.processes);
    s.tabs(
        [x + 12, y + 99, w - 24, 30],
        4,
        [
            (6611, "D’où elle vient", !p.members),
            (6612, &count, p.members),
        ],
    );
    if p.members {
        list(s, p, &members, a);
    } else {
        facts(s, [x + 14, y + 138, w - 28, 0], of_app(app));
    }
}

fn values(s: &mut Sheet, a: Area, uses: &Uses) {
    for (k, [x, y, w, _]) in columns(a, 6, Measure::ALL) {
        s.text([x, y, w, 18], TITLES[k as usize].1, 12, 400, SOFT);
        s.verbatim([x, y + 18, w, 22], value(k, uses[k as usize]), 14, 600, INK);
    }
}

fn list(s: &mut Sheet, p: &Panel, members: &[&Process], [x, y, w, h]: Area) {
    let (top, foot) = (y + 136, y + h - 35);
    let rows = (foot - top) / ROW;
    let shown = pager(
        s,
        &p.member_page,
        members.len(),
        rows,
        [x + w - 6, foot],
        6613,
    );
    for (i, q) in members[shown].iter().enumerate() {
        let f = &q.facts;
        let what = match &*f.services {
            [] => tr(state_label(q.window, "Fenêtre visible", "Sans fenêtre")).into_owned(),
            list => list.join(", "),
        };
        let cell = |k: Measure| (value(k, q.uses[k as usize]), 0.);
        let line = Line {
            id: f.pid,
            detail: format!("{} · {what}", f.pid),
            cells: vec![cell(Measure::Cpu), cell(Measure::Ram)],
            widths: vec![64, 82],
            ..Line::default()
        };
        let a = [x + 8, top + i as i32 * ROW, w - 16, ROW - 2];
        let role = Kind::Usage(line.into());
        s.add(6640 + i as u32, a, f.file.image.clone(), role);
    }
}

fn facts(s: &mut Sheet, [x, mut y, w, _]: Area, list: Vec<Fact>) {
    for (title, value, more) in list {
        s.text([x, y, 112, 22], title, 13, 400, SOFT);
        let ink = if value == tr(UNKNOWN) { SOFT } else { INK };
        s.verbatim([x + 116, y, w - 116, 22], value, 13, 500, ink);
        y += 24;
        if let Some(more) = more {
            s.verbatim([x + 116, y - 5, w - 116, 18], more, 12, 400, SOFT);
            y += 16;
        }
    }
}

fn of_app(app: &App) -> Vec<Fact> {
    let f = &app.main;
    let user = match account::of(f) {
        Some(Account::Mine) => "Le tien",
        Some(Account::System) => "Compte système de Windows",
        Some(Account::Other) => "Un autre compte",
        None => UNKNOWN,
    };
    let signed = match f.file.signature() {
        None => tr("Vérification…").into_owned(),
        Some(Signature::Valid(who)) => format!("{}, {who}", tr("Valide")),
        Some(Signature::Invalid) => tr("Non valide").into_owned(),
        Some(Signature::Missing) => tr("Aucune signature").into_owned(),
        Some(Signature::Unknown) => tr(UNKNOWN).into_owned(),
    };
    vec![
        ("Lancée par", origin(f), None),
        ("Démarrée", started(f.created), None),
        place(f),
        ("Signature", signed, None),
        ("Compte", tr(user).into_owned(), None),
    ]
}
fn of_process(q: &Process) -> Vec<Fact> {
    let f = &q.facts;
    let window = state_label(q.window, "Fenêtre visible", "Sans fenêtre");
    // Une application lance plusieurs copies d’elle-même : le numéro dit laquelle.
    let by = match &f.origin {
        Origin::Program(by, pid) if !by.windows => format!("{} ({pid})", by.image),
        _ => origin(f),
    };
    let mut list = vec![
        ("Numéro (PID)", f.pid.to_string(), None),
        ("Lancé par", by, None),
        ("Démarré", started(f.created), None),
        ("Fenêtre", tr(window).into_owned(), None),
        ("Fils d’exécution", q.threads.to_string(), None),
        place(f),
    ];
    if !f.services.is_empty() {
        list.push(("Services", f.services.join(", "), None));
    }
    list
}
fn place(f: &Facts) -> Fact {
    let folder = f.file.path.as_deref().and_then(|p| p.rsplit_once('\\'));
    match folder {
        Some((folder, file)) => ("Fichier", file.into(), Some(shorten(folder, 58))),
        None => ("Fichier", tr(UNKNOWN).into_owned(), None),
    }
}
/// Le début et la fin d’un dossier disent d’où il vient : couper au milieu.
fn shorten(text: &str, most: usize) -> String {
    let n = text.chars().count();
    if n <= most {
        return text.into();
    }
    let half = (most - 1) / 2;
    let head: String = text.chars().take(half).collect();
    let tail: String = text.chars().skip(n - half).collect();
    format!("{head}…{tail}")
}

fn origin(f: &Facts) -> String {
    let desktop = |image: &str| image.eq_ignore_ascii_case("explorer.exe");
    match &f.origin {
        Origin::Kernel => tr("Windows, au démarrage du PC").into_owned(),
        Origin::Closed if desktop(&f.file.image) => {
            tr("Windows, à l’ouverture de session").into_owned()
        }
        Origin::Closed => tr("Non disponible, ce programme est fermé").into_owned(),
        Origin::Program(by, _) if desktop(&by.image) => {
            format!("{} ({})", tr("Bureau de Windows"), by.image)
        }
        Origin::Program(by, _) if by.windows => format!("Windows ({})", by.image),
        Origin::Program(by, _) if *by.name == *by.image => by.image.clone(),
        Origin::Program(by, _) => format!("{} ({})", by.name, by.image),
    }
}

/// Dans les habitudes de Windows : « 09:12 » ou « 9:12 AM », avec la date si ce n’est pas aujourd’hui.
fn started(created: u64) -> String {
    let local = |t: u64| {
        let t = FILETIME {
            dwLowDateTime: t as u32,
            dwHighDateTime: (t >> 32) as u32,
        };
        let (mut utc, mut here) = (SYSTEMTIME::default(), SYSTEMTIME::default());
        // SAFETY: structures locales ; un fuseau nul désigne celui du PC.
        let done = unsafe {
            FileTimeToSystemTime(&t, &mut utc) != 0
                && SystemTimeToTzSpecificLocalTime(null(), &utc, &mut here) != 0
        };
        done.then_some(here)
    };
    let now = archive::now() * 10_000_000 + 116_444_736_000_000_000;
    let Some((t, today)) = local(created).filter(|_| created > 0).zip(local(now)) else {
        return tr(UNKNOWN).into_owned();
    };
    let (mut hour, mut day) = ([0u16; 32], [0u16; 40]);
    // SAFETY: tampons à la taille annoncée ; un nom nul désigne les réglages régionaux du compte.
    let (n, k) = unsafe {
        (
            GetTimeFormatEx(null(), TIME_NOSECONDS, &t, null(), hour.as_mut_ptr(), 32),
            GetDateFormatEx(
                null(),
                DATE_SHORTDATE,
                &t,
                null(),
                day.as_mut_ptr(),
                40,
                null(),
            ),
        )
    };
    let text = |s: &[u16], n: i32| String::from_utf16_lossy(&s[..(n - 1).max(0) as usize]);
    let date = |t: &SYSTEMTIME| (t.wYear, t.wMonth, t.wDay);
    if date(&t) == date(&today) {
        format!("{}, {}", tr("Aujourd’hui"), text(&hour, n))
    } else {
        format!("{} {}", text(&day, k), text(&hour, n))
    }
}

#[test]
fn a_long_folder_keeps_both_ends() {
    assert_eq!(shorten("C:\\Jeux", 58), "C:\\Jeux");
    let long = shorten(&format!("C:\\Program Files\\{}\\bin", "é".repeat(90)), 41);
    assert!(long.starts_with("C:\\Program Files") && long.ends_with("\\bin"));
    assert_eq!(long.chars().count(), 41);
}
