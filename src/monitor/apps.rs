//! Qui utilise le PC : un relevé par seconde, groupé par application. Lecture seule.
//! La ligne de commande n’est jamais lue : elle peut contenir un mot de passe ou une clé.
pub(crate) mod account;
pub(crate) mod file;
mod windows;

use file::File;
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
    time::Instant,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Measure {
    Cpu,
    Ram,
    Gpu,
    Vram,
    Io,
}
impl Measure {
    pub(crate) const ALL: [Self; 5] = [Self::Cpu, Self::Ram, Self::Gpu, Self::Vram, Self::Io];
}

/// Dans l’ordre de `Measure` : processeur et GPU en dixièmes de pour cent, mémoires en Kio,
/// lecture et écriture en Kio par seconde. `None` : Windows ne le donne pas.
pub(crate) type Uses = [Option<u32>; 5];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Kind {
    Open,
    Background,
    Windows,
}

/// Ce qui ne change pas pendant la vie d’un processus.
#[derive(Debug)]
pub(crate) struct Facts {
    pub(crate) pid: u32,
    /// Heure de Windows, en unités de 100 ns depuis 1601.
    pub(crate) created: u64,
    pub(crate) file: Arc<File>,
    pub(crate) origin: Origin,
    pub(crate) services: Vec<String>,
}
#[derive(Debug, Clone)]
pub(crate) enum Origin {
    /// Démarré par le noyau.
    Kernel,
    Program(Arc<File>, u32),
    /// Le programme qui l’a lancé était déjà fermé au premier relevé.
    Closed,
}

#[derive(Debug)]
pub(crate) struct Process {
    pub(crate) app: u32,
    pub(crate) facts: Arc<Facts>,
    pub(crate) uses: Uses,
    pub(crate) threads: u32,
    pub(crate) window: bool,
}
#[derive(Debug)]
pub(crate) struct App {
    /// Stable d’un relevé et d’un démarrage à l’autre : empreinte du fichier et du service.
    pub(crate) id: u32,
    pub(crate) name: Arc<str>,
    pub(crate) kind: Kind,
    /// Son processus principal.
    pub(crate) main: Arc<Facts>,
    pub(crate) processes: u32,
    pub(crate) uses: Uses,
}
impl App {
    fn rank(&self, measure: Measure) -> (std::cmp::Reverse<Option<u32>>, &str) {
        (std::cmp::Reverse(self.uses[measure as usize]), &self.name)
    }
}
#[derive(Debug, Default)]
pub(crate) struct Reading {
    pub(crate) apps: Vec<App>,
    pub(crate) processes: Vec<Process>,
}
impl Reading {
    /// Du plus gros au plus petit. À égalité, l’ordre alphabétique évite que la liste sautille.
    pub(crate) fn ranked(&self, measure: Measure, kind: Option<Kind>) -> Vec<&App> {
        let mut list: Vec<_> = self
            .apps
            .iter()
            .filter(|a| kind.is_none_or(|k| a.kind == k))
            .collect();
        list.sort_by_key(|a| a.rank(measure));
        list
    }
    /// La première application, si elle utilise vraiment cette mesure.
    #[cfg(any(test, feature = "mobile-trust-rgb-owner"))]
    pub(crate) fn first(&self, measure: Measure) -> Option<&App> {
        self.apps
            .iter()
            .min_by_key(|a| a.rank(measure))
            .filter(|a| a.uses[measure as usize].is_some_and(|v| v > 0))
    }
    pub(crate) fn app(&self, id: u32) -> Option<&App> {
        self.apps.iter().find(|a| a.id == id)
    }
    pub(crate) fn of(&self, app: u32, measure: Measure) -> Vec<&Process> {
        let mut list: Vec<_> = self.processes.iter().filter(|p| p.app == app).collect();
        list.sort_by_key(|p| (std::cmp::Reverse(p.uses[measure as usize]), p.facts.created));
        list
    }
    pub(crate) fn total(&self, measure: Measure) -> Option<u64> {
        self.apps
            .iter()
            .filter_map(|a| a.uses[measure as usize].map(u64::from))
            .reduce(|a, b| a + b)
    }
}

/// Un processus tel que Windows le donne, en une seule lecture pour tous.
#[derive(Clone, Debug, Default)]
struct Raw {
    pid: u32,
    parent: u32,
    created: u64,
    image: String,
    threads: u32,
    /// Temps de processeur depuis le lancement, en unités de 100 ns.
    cpu: u64,
    private: u64,
    io: u64,
}
/// Part de chaque moteur du GPU, en pour cent, et mémoire vidéo en octets.
#[derive(Default)]
struct Gpu {
    engines: Vec<(u32, u64, f64)>,
    memory: HashMap<u32, u64>,
}

struct Seen {
    facts: Arc<Facts>,
    parent: Option<u32>,
    cpu: u64,
    io: u64,
    /// A déjà montré une fenêtre : réduite dans la zone de notification, elle garde son nom.
    shown: bool,
}

#[derive(Default)]
pub(super) struct Tracker {
    system: windows::System,
    seen: HashMap<u32, Seen>,
    previous: Option<(Instant, u64)>,
}

impl Tracker {
    pub(super) fn sample(&mut self) -> Option<Arc<Reading>> {
        self.system.forget();
        let list = self.system.processes()?;
        let clock = (Instant::now(), self.system.processor_time()?);
        let windows = self.system.windows();
        let gpu = self.system.gpu();
        let reading = self.read(list, clock, &windows, gpu.as_ref());
        // Les applications d’abord : ce sont elles que l’on regarde.
        let of_kind = |k| reading.apps.iter().filter(move |a| a.kind == k);
        file::draw_icons(
            [Kind::Open, Kind::Background, Kind::Windows]
                .into_iter()
                .flat_map(of_kind)
                .map(|a| &a.main.file),
        );
        Some(Arc::new(reading))
    }

    fn read(
        &mut self,
        mut list: Vec<Raw>,
        clock: (Instant, u64),
        windows: &HashSet<u32>,
        gpu: Option<&Gpu>,
    ) -> Reading {
        // Un parent est toujours plus ancien que son enfant.
        list.sort_by_key(|p| (p.created, p.pid));
        let alive: HashMap<u32, u64> = list.iter().map(|p| (p.pid, p.created)).collect();
        self.seen
            .retain(|pid, s| alive.get(pid) == Some(&s.facts.created));
        let span = self.previous.replace(clock).and_then(|(then, total)| {
            let ms = clock.0.checked_duration_since(then)?.as_millis() as u64;
            let ticks = clock.1.checked_sub(total)?;
            (ms > 0 && ticks > 0).then_some((ms, ticks))
        });
        let mut uses = HashMap::with_capacity(list.len());
        for p in &list {
            if !self.seen.contains_key(&p.pid) {
                let parent = alive
                    .get(&p.parent)
                    .is_some_and(|c| p.parent == KERNEL || *c <= p.created && p.parent != p.pid)
                    .then_some(p.parent);
                let facts = self.meet(p, parent);
                // Né entre deux relevés : tout son temps compte. Au premier relevé, `span` est vide.
                self.seen.insert(
                    p.pid,
                    Seen {
                        facts: Arc::new(facts),
                        parent,
                        cpu: 0,
                        io: 0,
                        shown: false,
                    },
                );
            }
            let s = self.seen.get_mut(&p.pid).unwrap();
            let (cpu, io) = (
                p.cpu.saturating_sub(std::mem::replace(&mut s.cpu, p.cpu)),
                p.io.saturating_sub(std::mem::replace(&mut s.io, p.io)),
            );
            s.shown |= windows.contains(&p.pid);
            uses.insert(
                p.pid,
                [
                    span.map(|(_, ticks)| ratio(cpu, 1000, ticks).min(1000)),
                    // Windows y range, compressée, la mémoire des autres sans dire de qui.
                    (p.image != "Memory Compression").then(|| clamp(p.private >> 10)),
                    None,
                    gpu.map(|g| clamp(g.memory.get(&p.pid).copied().unwrap_or(0) >> 10)),
                    span.map(|(ms, _)| ratio(io, 1000, ms << 10)),
                ],
            );
        }
        let order: Vec<u32> = list.iter().map(|p| p.pid).collect();
        let main = group(&self.seen, &order);
        let mut apps: Vec<App> = vec![];
        let mut place: HashMap<u32, usize> = HashMap::new();
        for p in &list {
            let at = *place.entry(main[&p.pid]).or_insert_with(|| {
                let s = &self.seen[&main[&p.pid]];
                apps.push(App {
                    id: identity(&s.facts),
                    name: name(&s.facts),
                    kind: kind(s),
                    main: s.facts.clone(),
                    processes: 0,
                    uses: [None; 5],
                });
                apps.len() - 1
            });
            let app = &mut apps[at];
            app.processes += 1;
            if windows.contains(&p.pid) && app.kind == Kind::Background {
                app.kind = Kind::Open;
            }
            for (sum, v) in app.uses.iter_mut().zip(uses[&p.pid]) {
                if let Some(v) = v {
                    *sum = Some(sum.unwrap_or(0).saturating_add(v));
                }
            }
        }
        if let Some(gpu) = gpu {
            let of_app =
                busiest(gpu.engines.iter().filter_map(|(pid, engine, v)| {
                    Some((place[main.get(pid)?] as u32, *engine, *v))
                }));
            for (i, app) in apps.iter_mut().enumerate() {
                app.uses[Measure::Gpu as usize] =
                    Some(of_app.get(&(i as u32)).copied().unwrap_or(0));
            }
            let of_process = busiest(gpu.engines.iter().copied());
            for (pid, u) in &mut uses {
                u[Measure::Gpu as usize] = Some(of_process.get(pid).copied().unwrap_or(0));
            }
        }
        let processes = list
            .iter()
            .map(|p| Process {
                app: apps[place[&main[&p.pid]]].id,
                facts: self.seen[&p.pid].facts.clone(),
                uses: uses[&p.pid],
                threads: p.threads,
                window: windows.contains(&p.pid),
            })
            .collect();
        Reading { apps, processes }
    }

    fn meet(&mut self, p: &Raw, parent: Option<u32>) -> Facts {
        let origin = match parent.and_then(|id| self.seen.get(&id)) {
            _ if p.parent == 0 || p.pid == KERNEL => Origin::Kernel,
            Some(s) => Origin::Program(s.facts.file.clone(), s.facts.pid),
            None => Origin::Closed,
        };
        let from_services = matches!(&origin, Origin::Program(f, _) if f.image.eq_ignore_ascii_case("services.exe"));
        Facts {
            pid: p.pid,
            created: p.created,
            file: self.system.file(p),
            origin,
            services: if from_services {
                self.system.services(p.pid)
            } else {
                vec![]
            },
        }
    }
}

const KERNEL: u32 = 4;

fn clamp(v: u64) -> u32 {
    v.min(u32::MAX.into()) as u32
}
fn ratio(part: u64, scale: u64, whole: u64) -> u32 {
    let (part, whole) = (u128::from(part) * u128::from(scale), u128::from(whole));
    clamp(((part + whole / 2) / whole) as u64)
}

/// Comme le Gestionnaire des tâches : la part affichée est celle du moteur le plus occupé.
fn busiest(shares: impl Iterator<Item = (u32, u64, f64)>) -> HashMap<u32, u32> {
    let mut engines: HashMap<(u32, u64), f64> = HashMap::new();
    for (who, engine, v) in shares {
        *engines.entry((who, engine)).or_default() += v;
    }
    let mut most: HashMap<u32, u32> = HashMap::new();
    for ((who, _), v) in engines {
        let v = (v.clamp(0., 100.) * 10.).round() as u32;
        let top = most.entry(who).or_default();
        *top = v.max(*top);
    }
    most
}

/// Une partie de Windows ne répond pas de ce qu’elle lance : l’Explorateur ouvre tout le reste.
fn windows_part(s: &Seen) -> bool {
    let f = &s.facts.file;
    f.windows && (!s.shown || f.shell)
}
fn kind(s: &Seen) -> Kind {
    if windows_part(s) {
        Kind::Windows
    } else {
        Kind::Background
    }
}

/// À chaque processus, le processus principal de son application.
fn group(seen: &HashMap<u32, Seen>, order: &[u32]) -> HashMap<u32, u32> {
    // 1. Un enfant suit celui qui l’a lancé, sauf s’il est une application à part entière.
    let mut root: HashMap<u32, u32> = HashMap::with_capacity(order.len());
    for pid in order {
        let s = &seen[pid];
        let own = &s.facts.file;
        if own.path.is_none() && s.parent == Some(KERNEL) {
            root.insert(*pid, KERNEL);
            continue;
        }
        let above = s.parent.and_then(|p| root.get(&p)).copied();
        let follows = above.filter(|p| {
            let (a, theirs) = (&seen[p], &seen[p].facts.file);
            // Un script caché n’est qu’un lanceur : ce qu’il lance porte son propre nom.
            let launcher =
                theirs.host && !a.shown && !own.image.eq_ignore_ascii_case("conhost.exe");
            !launcher
                && !windows_part(a)
                && own.game == theirs.game
                && (!s.shown || own.same_house(theirs))
        });
        root.insert(*pid, follows.unwrap_or(*pid));
    }
    // 2. Le même fichier, ou un service rangé avec son application, ne fait qu’une ligne.
    let mut heads: Vec<u32> = order.iter().copied().filter(|p| root[p] == *p).collect();
    heads.sort_by_key(|p| {
        let s = &seen[p];
        (!s.shown, s.facts.file.image.len(), s.facts.created, *p)
    });
    let mut houses: HashMap<&str, Vec<u32>> = HashMap::new();
    let mut joined: HashMap<u32, u32> = HashMap::new();
    for pid in heads {
        let s = &seen[&pid];
        let mates = houses.entry(&s.facts.file.folder).or_default();
        let found = mates.iter().copied().find(|m| {
            let (a, b) = (&s.facts, &seen[m].facts);
            // Même dossier : `houses` les range par là. Windows garde la casse de chaque lancement.
            if a.file.image.eq_ignore_ascii_case(&b.file.image) {
                return a.services == b.services;
            }
            !s.shown && !a.file.windows && !b.file.windows && a.file.beside(&b.file)
        });
        if found.is_none() {
            mates.push(pid);
        }
        joined.insert(pid, found.unwrap_or(pid));
    }
    root.values_mut().for_each(|r| *r = joined[r]);
    root
}

/// Un hôte de services porte le nom de ce qu’il héberge.
fn name(facts: &Facts) -> Arc<str> {
    match &*facts.services {
        [] => facts.file.name.clone(),
        _ if !facts.file.image.eq_ignore_ascii_case("svchost.exe") => facts.file.name.clone(),
        [one] => one.as_str().into(),
        [first, others @ ..] => format!("{first} + {}", others.len()).into(),
    }
}
fn identity(facts: &Facts) -> u32 {
    let file = facts.file.path.as_deref().unwrap_or(&facts.file.image);
    // FNV-1a : assez pour distinguer quelques centaines de noms, et stable.
    file.to_lowercase()
        .bytes()
        .chain(facts.services.iter().flat_map(|s| s.bytes()))
        .fold(0x811c9dc5, |h, b| {
            (h ^ u32::from(b)).wrapping_mul(0x01000193)
        })
}

#[cfg(test)]
mod tests;
#[cfg(test)]
pub(crate) use tests::fictive;
