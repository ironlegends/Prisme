//! Regroupement et parts, sur des processus inventés ; puis un vrai relevé, sans rien afficher.
use super::*;
use std::time::Duration;

const WINDOWS: &str = "C:\\Windows";

/// Un PC inventé : numéro, parent, chemin (vide pour le noyau), éditeur, services.
type Row = (
    u32,
    u32,
    &'static str,
    &'static str,
    &'static [&'static str],
);
fn tracker(rows: &[Row]) -> (Tracker, Vec<Raw>) {
    let mut t = Tracker::default();
    let mut list = vec![];
    let mut files: HashMap<&str, Arc<File>> = HashMap::new();
    for (i, &(pid, parent, path, publisher, services)) in rows.iter().enumerate() {
        let image = path.rsplit('\\').next().unwrap();
        let place = path.contains('\\').then(|| path.to_string());
        let file = files.entry(path).or_insert_with(|| {
            Arc::new(File::described(
                place,
                image,
                WINDOWS,
                String::new(),
                publisher.into(),
            ))
        });
        let created = i as u64 + 1;
        t.seen.insert(
            pid,
            Seen {
                facts: Arc::new(Facts {
                    pid,
                    created,
                    file: file.clone(),
                    origin: Origin::Closed,
                    services: services.iter().map(|s| s.to_string()).collect(),
                }),
                parent: rows.iter().any(|r| r.0 == parent).then_some(parent),
                cpu: 0,
                io: 0,
                shown: false,
            },
        );
        list.push(Raw {
            pid,
            parent,
            created,
            image: image.into(),
            ..Default::default()
        });
    }
    (t, list)
}
fn names(reading: &Reading) -> Vec<(String, Kind, u32)> {
    let mut v: Vec<_> = reading
        .apps
        .iter()
        .map(|a| (a.name.to_string(), a.kind, a.processes))
        .collect();
    v.sort_by(|a, b| a.0.cmp(&b.0));
    v
}

#[test]
fn processes_join_the_program_that_answers_for_them() {
    const MS: &str = "Microsoft Corporation";
    let (mut t, list) = tracker(&[
        (4, 0, "System", "", &[]),
        (9, 4, "Registry", "", &[]),
        (8, 4, "Secure System", "", &[]),
        (10, 4, "C:\\Windows\\System32\\services.exe", MS, &[]),
        (
            11,
            10,
            "C:\\Windows\\System32\\svchost.exe",
            MS,
            &["Mises à jour"],
        ),
        (
            12,
            10,
            "C:\\Windows\\System32\\svchost.exe",
            MS,
            &["Audio", "Points audio"],
        ),
        (
            13,
            10,
            "C:\\Windows\\System32\\Driver\\pilote.exe",
            "Carte SA",
            &["Pilote"],
        ),
        (20, 99, "C:\\Windows\\explorer.exe", MS, &[]),
        // Un éditeur de code lance un outil et un terminal : il en répond.
        (30, 20, "C:\\Apps\\Code\\code.exe", MS, &[]),
        (31, 30, "C:\\Apps\\Code\\code.exe", MS, &[]),
        (32, 30, "C:\\Windows\\System32\\cmd.exe", MS, &[]),
        (33, 32, "D:\\Outils\\node.exe", "", &[]),
        // Un lanceur, son navigateur, et un jeu qui a sa propre fenêtre.
        (40, 20, "C:\\Steam\\steam.exe", "Valve", &[]),
        (41, 40, "C:\\Steam\\bin\\web.exe", "Valve", &[]),
        (
            42,
            40,
            "C:\\Steam\\steamapps\\common\\Course\\course.exe",
            "",
            &[],
        ),
        (
            43,
            42,
            "C:\\Steam\\steamapps\\common\\Course\\bin\\rapport.exe",
            "",
            &[],
        ),
        // Un service rangé à côté de son application, lancé par Windows.
        (50, 20, "C:\\Prisme\\Prisme.exe", "", &[]),
        (51, 10, "C:\\Prisme\\Prisme-Cooling.exe", "", &[]),
        // Un script lancé en silence n’est pas « une partie de Windows ».
        (60, 11, "C:\\Windows\\System32\\wscript.exe", MS, &[]),
        (61, 60, "C:\\Windows\\System32\\conhost.exe", MS, &[]),
        (62, 60, "D:\\Outils\\python.exe", "", &[]),
        // Windows garde la casse de chaque lancement.
        (63, 60, "D:\\OUTILS\\Python.exe", "", &[]),
    ]);
    let windows = HashSet::from([20, 31, 41, 42]);
    let clock = (Instant::now(), 0);
    let r = t.read(list.clone(), clock, &windows, None);
    use Kind::*;
    assert_eq!(
        names(&r),
        [
            ("Audio + 1".into(), Windows, 1),
            ("Mises à jour".into(), Windows, 1),
            ("Prisme.exe".into(), Background, 2),
            ("System".into(), Windows, 3),
            ("code.exe".into(), Open, 4),
            ("course.exe".into(), Open, 2),
            ("explorer.exe".into(), Windows, 1),
            ("pilote.exe".into(), Background, 1),
            ("python.exe".into(), Background, 2),
            ("services.exe".into(), Windows, 1),
            ("steam.exe".into(), Open, 2),
            ("wscript.exe".into(), Background, 2),
        ]
    );
    // Réduite dans la zone de notification, une application garde son nom et sa place.
    let id = |r: &Reading, name: &str| r.apps.iter().find(|a| &*a.name == name).map(|a| a.id);
    let later = t.read(list, clock, &HashSet::from([20]), None);
    assert_eq!(id(&r, "course.exe"), id(&later, "course.exe"));
    assert!(later.apps.iter().all(|a| a.kind != Open));
    assert_eq!(r.apps.len(), later.apps.len());
}

#[test]
fn first_uses_the_same_ties_as_the_full_list() {
    let mut r = Arc::try_unwrap(fictive(0)).unwrap();
    for a in &mut r.apps {
        a.uses[Measure::Cpu as usize] = Some(1);
    }
    assert_eq!(&*r.first(Measure::Cpu).unwrap().name, "Mémoire");
    r.apps[1].name = r.apps[2].name.clone();
    assert_eq!(r.first(Measure::Cpu).unwrap().id, r.apps[1].id);
}

#[test]
fn shares_are_unknown_first_then_add_up() {
    let (mut t, mut list) = tracker(&[
        (4, 0, "System", "", &[]),
        (30, 4, "C:\\Apps\\Rendu\\rendu.exe", "", &[]),
        (31, 30, "C:\\Apps\\Rendu\\calcul.exe", "", &[]),
    ]);
    let start = Instant::now();
    let none = HashSet::new();
    let use_of = |r: &Reading, m: Measure| {
        let app = r.apps.iter().find(|a| &*a.name == "rendu.exe").unwrap();
        app.uses[m as usize]
    };
    list[1].private = 3 << 20;
    list[0].image = "Memory Compression".into();
    list[0].private = 9 << 30;
    let first = t.read(list.clone(), (start, 1000), &none, None);
    assert_eq!(use_of(&first, Measure::Cpu), None);
    assert_eq!(use_of(&first, Measure::Io), None);
    assert_eq!(use_of(&first, Measure::Gpu), None);
    assert_eq!(use_of(&first, Measure::Ram), Some(3 << 10));
    // La mémoire compressée n’est à personne : elle ne désigne pas un responsable.
    assert_eq!(first.total(Measure::Ram), Some(3 << 10));
    assert!(first.first(Measure::Cpu).is_none());

    list[1].cpu = 100;
    list[2].cpu = 150;
    list[2].io = 4 << 20;
    // Le même moteur s’additionne entre processus ; deux moteurs ne s’additionnent pas.
    let gpu = Gpu {
        engines: vec![(30, 7, 20.), (31, 7, 30.), (31, 8, 45.), (77, 7, 9.)],
        memory: HashMap::from([(31, 5 << 20)]),
    };
    let at = (start + Duration::from_secs(2), 2000);
    let r = t.read(list.clone(), at, &none, Some(&gpu));
    assert_eq!(use_of(&r, Measure::Cpu), Some(250));
    assert_eq!(use_of(&r, Measure::Io), Some(2 << 10));
    assert_eq!(use_of(&r, Measure::Gpu), Some(500));
    assert_eq!(use_of(&r, Measure::Vram), Some(5 << 10));
    let app = r.first(Measure::Gpu).unwrap();
    let parts: Vec<_> = r
        .of(app.id, Measure::Gpu)
        .iter()
        .map(|p| p.uses[2])
        .collect();
    assert_eq!(parts, [Some(450), Some(200)]);

    // Un numéro repris par un autre programme ne reçoit pas le temps de l’ancien.
    list[2].created = 90;
    list[2].cpu = 10;
    let at = (start + Duration::from_secs(3), 3000);
    let r = t.read(list, at, &none, None);
    let total: u64 = r.total(Measure::Cpu).unwrap();
    assert_eq!(total, 10);
}

#[test]
fn a_real_reading_stays_light() {
    let mut t = Tracker::default();
    t.sample().unwrap();
    std::thread::sleep(Duration::from_millis(300));
    let started = Instant::now();
    let r = t.sample().unwrap();
    println!(
        "{} applications, {} processes, sampled in {:?}",
        r.apps.len(),
        r.processes.len(),
        started.elapsed()
    );
    assert!(r.apps.len() > 5 && r.apps.len() < r.processes.len());
    let sum: u32 = r.apps.iter().map(|a| a.processes).sum();
    assert_eq!(sum as usize, r.processes.len());
    assert!(r.total(Measure::Cpu).unwrap() <= 1100);
}

/// Un relevé inventé, pour essayer les pages sans montrer les programmes du PC.
pub(crate) fn fictive(more: u32) -> Arc<Reading> {
    let mut reading = Reading::default();
    type Part = (&'static str, Uses);
    let list: [(&str, &str, Kind, &[Part]); 4] = [
        (
            "Rendu 3D",
            "C:\\Atelier\\rendu.exe",
            Kind::Open,
            &[
                (
                    "rendu.exe",
                    [Some(20), Some(900_000), Some(150), Some(400_000), Some(0)],
                ),
                (
                    "calcul.exe",
                    [Some(310), Some(600_000), Some(0), Some(0), Some(2_000)],
                ),
            ],
        ),
        (
            "Navigateur",
            "C:\\Web\\navigateur.exe",
            Kind::Open,
            &[(
                "navigateur.exe",
                [Some(40), Some(2_400_000), Some(30), Some(90_000), None],
            )],
        ),
        // Un nom d’application égal à un mot de Prisme reste tel quel dans toutes les langues.
        (
            "Mémoire",
            "",
            Kind::Background,
            &[("memoire.exe", [None; 5])],
        ),
        (
            "System",
            "",
            Kind::Windows,
            &[("System", [Some(5), Some(200), Some(0), Some(0), Some(0)])],
        ),
    ];
    for (i, (name, path, kind, processes)) in list.into_iter().enumerate() {
        let id = i as u32 + 1;
        let mut uses = [None; 5];
        let facts: Vec<_> = processes
            .iter()
            .enumerate()
            .map(|(n, (image, _))| {
                let path = (!path.is_empty()).then(|| path.to_string());
                Arc::new(Facts {
                    pid: if kind == Kind::Windows {
                        KERNEL
                    } else {
                        id * 100 + n as u32
                    },
                    created: 133_000_000_000_000_000,
                    file: Arc::new(File::described(
                        path,
                        image,
                        WINDOWS,
                        name.into(),
                        String::new(),
                    )),
                    origin: Origin::Closed,
                    services: vec![],
                })
            })
            .collect();
        for (facts, (_, own)) in facts.iter().zip(processes) {
            let mut own = *own;
            own[0] = own[0].map(|v| v + more / 10);
            for (sum, v) in uses.iter_mut().zip(own) {
                *sum = v.map(|v| v + sum.unwrap_or(0)).or(*sum);
            }
            reading.processes.push(Process {
                app: id,
                facts: facts.clone(),
                uses: own,
                threads: 8,
                window: kind == Kind::Open,
            });
        }
        reading.apps.push(App {
            id,
            name: name.into(),
            kind,
            main: facts[0].clone(),
            processes: facts.len() as u32,
            uses,
        });
    }
    Arc::new(reading)
}
