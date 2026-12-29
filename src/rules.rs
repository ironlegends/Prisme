//! Macros : déclencheurs, actions et choix de la prochaine règle à jouer.
use serde::{Deserialize, Serialize};
mod editor;
pub mod files;
mod program;
pub use editor::{Editor, PAD};
pub use program::*;
mod playback;
use crate::processes::session;
pub use playback::Playback;
use std::collections::HashMap;
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use std::time::{Duration, Instant};
use windows_sys::Win32::{
    Foundation::SYSTEMTIME,
    System::{
        Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS},
        SystemInformation::{GetLocalTime, GetTickCount},
    },
    UI::{
        Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO},
        WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId},
    },
};

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Book {
    #[serde(
        default,
        skip_serializing_if = "String::is_empty",
        deserialize_with = "label"
    )]
    pub name: String,
    pub rules: Vec<Rule>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Rule {
    #[serde(
        default,
        skip_serializing_if = "String::is_empty",
        deserialize_with = "label"
    )]
    pub name: String,
    pub trigger: Trigger,
    pub value: String,
    pub action: Action,
    pub enabled: bool,
    #[serde(default, skip_serializing_if = "Program::plain")]
    pub program: Program,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum Trigger {
    Foreground,
    Start,
    Exit,
    Idle,
    Resume,
    Clock,
    Shortcut,
    Power,
    BatteryBelow,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum Action {
    Scene(usize),
    Saved(usize),
    Next,
    Previous,
    TogglePlaylist,
    Level(u8),
    Pause,
    Media(u8),
}

impl Rule {
    /// The same trigger and steps cannot be armed twice by a layer merge.
    pub fn same_steps(&self, other: &Self) -> bool {
        self.trigger == other.trigger
            && self.action == other.action
            && self.program == other.program
            && self.value.eq_ignore_ascii_case(&other.value)
    }

    pub fn shortcut(&self) -> Option<u8> {
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::VK_F1;
        if self.trigger != Trigger::Shortcut {
            return None;
        }
        match *self.value.as_bytes() {
            [n @ b'1'..=b'9'] => Some(n),
            [b'F', n @ b'1'..=b'9'] => Some(VK_F1 as u8 + (n - b'1')),
            [b'F', b'1', n @ (b'0' | b'1')] => Some(VK_F1 as u8 + 9 + (n - b'0')),
            _ => None,
        }
    }

    pub fn valid(&self) -> bool {
        use Trigger::*;
        let value = &self.value;
        let valid_trigger = match self.trigger {
            Foreground | Start | Exit => {
                value.len() > 4
                    && value.encode_utf16().count() <= 255
                    && value.to_ascii_lowercase().ends_with(".exe")
                    && !value.contains(['\\', '/', ':', '*', '?', '"', '<', '>', '|'])
                    && !value.chars().any(hidden_control)
            }
            Idle | Resume => {
                value.bytes().all(|c| c.is_ascii_digit())
                    && matches!(value.parse::<u32>(), Ok(1..=2_147_483))
            }
            Clock => matches!(
                value.as_bytes(),
                [b'0'..=b'1', b'0'..=b'9', b':', b'0'..=b'5', b'0'..=b'9']
                    | [b'2', b'0'..=b'3', b':', b'0'..=b'5', b'0'..=b'9']
            ),
            Shortcut => self.shortcut().is_some(),
            Power => matches!(value.as_str(), "AC" | "DC"),
            BatteryBelow => {
                value.len() <= 3
                    && value.bytes().all(|c| c.is_ascii_digit())
                    && matches!(value.parse::<u8>(), Ok(1..=100))
            }
        };
        valid_trigger && self.valid_program()
    }

    fn condition(&self, s: &Sample) -> Option<bool> {
        use Trigger::*;
        match self.trigger {
            Foreground => Some(s.foreground.as_ref()? == &self.value.to_lowercase()),
            Start | Exit => s
                .running
                .get(&self.value.to_lowercase())?
                .map(|present| present == (self.trigger == Start)),
            Idle | Resume => {
                Some((s.idle_seconds? >= self.value.parse().ok()?) == (self.trigger == Idle))
            }
            Clock => Some(s.minute.as_ref()? == &self.value),
            Shortcut => None, // WM_HOTKEY est traité par la fenêtre.
            Power => Some(s.on_ac? == (self.value == "AC")),
            BatteryBelow => Some(s.battery? < self.value.parse().ok()?),
        }
    }
}

#[derive(Default)]
struct Sample {
    foreground: Option<String>,
    running: HashMap<String, Option<bool>>,
    idle_seconds: Option<u32>,
    minute: Option<String>,
    on_ac: Option<bool>,
    battery: Option<u8>,
}

impl Sample {
    fn power(&mut self, status: SYSTEM_POWER_STATUS) {
        // Les codes Windows 255 (inconnu) et 128 (sans batterie) ne valent jamais zéro.
        let present = status.BatteryFlag & 128 == 0;
        self.on_ac = match status.ACLineStatus {
            1 => Some(true),
            0 if present => Some(false),
            _ => None,
        };
        self.battery =
            (present && status.BatteryLifePercent <= 100).then_some(status.BatteryLifePercent);
    }
}

impl Action {
    pub(crate) fn retired(self, lib: &crate::studio::Library) -> bool {
        match self {
            Self::Scene(index) => crate::studio::SCENES
                .get(index)
                .is_some_and(|s| s.retired()),
            Self::Saved(index) => lib.profile(index).is_some_and(|p| p.look.scene.retired()),
            _ => false,
        }
    }
}

#[derive(Default)]
pub struct Matcher {
    previous: Vec<(Rule, Option<bool>)>,
    pending: Option<Receiver<Scan>>,
}

pub(crate) struct Scan {
    sample: Sample,
    front: Option<(usize, u32)>,
    epoch: u64,
    started: Instant,
}

impl Scan {
    // Prévu un cycle de 50 ms avant le test. Ne pas rejouer un résultat après un long retard.
    fn fresh(&self) -> bool {
        self.started.elapsed() < Duration::from_millis(150)
            && self.epoch == crate::desktop::output_epoch()
    }

    pub(crate) fn run(mut self, reply: Sender<Self>) {
        if self.fresh()
            && self
                .sample
                .processes(self.front.map(|(_, pid)| pid))
                .is_some()
        {
            let _ = reply.send(self);
        }
    }
}

impl Matcher {
    pub(crate) fn prepare(
        &mut self,
        book: &Book,
        allowed: impl Fn(&Rule) -> bool,
    ) -> Option<(Scan, Sender<Scan>)> {
        // Un seul travail en attente. Écarter le résultat arrivé après le dernier sondage.
        if self
            .pending
            .as_ref()
            .is_some_and(|rx| matches!(rx.try_recv(), Err(TryRecvError::Empty)))
        {
            return None;
        }
        self.pending = None;
        let mut sample = Sample::default();
        let mut foreground = false;
        for rule in &book.rules {
            if !matches!(
                rule.trigger,
                Trigger::Foreground | Trigger::Start | Trigger::Exit
            ) || !rule.enabled
                || !rule.valid()
                || !allowed(rule)
            {
                continue;
            }
            if rule.trigger == Trigger::Foreground {
                foreground = true;
            } else {
                sample
                    .running
                    .insert(rule.value.to_lowercase(), Some(false));
            }
        }
        let front = foreground.then(foreground_window).flatten();
        if front.is_none() && sample.running.is_empty() {
            return None;
        }
        let (tx, rx) = channel();
        self.pending = Some(rx);
        Some((
            Scan {
                sample,
                front,
                epoch: crate::desktop::output_epoch(),
                started: Instant::now(),
            },
            tx,
        ))
    }

    /// Recréer le matcher après une désactivation globale pour repartir sans événement.
    pub fn poll(&mut self, book: &Book, allowed: impl Fn(&Rule) -> bool) -> Vec<usize> {
        let mut s = self
            .pending
            .as_ref()
            .and_then(|rx| rx.try_recv().ok())
            .filter(Scan::fresh)
            .map(|mut scan| {
                if scan.front.is_some() && foreground_window() != scan.front {
                    scan.sample.foreground = None;
                }
                scan.sample
            })
            .unwrap_or_default();
        let mut idle = false;
        let mut power = false;
        for rule in book
            .rules
            .iter()
            .filter(|r| r.enabled && r.valid() && allowed(r))
        {
            match rule.trigger {
                Trigger::Idle | Trigger::Resume => idle = true,
                Trigger::Power | Trigger::BatteryBelow => power = true,
                Trigger::Clock if s.minute.is_none() => {
                    let mut time = SYSTEMTIME::default();
                    unsafe { GetLocalTime(&mut time) };
                    s.minute = Some(format!("{:02}:{:02}", time.wHour, time.wMinute));
                }
                _ => (),
            }
        }
        if power {
            let mut status = SYSTEM_POWER_STATUS::default();
            if unsafe { GetSystemPowerStatus(&mut status) } != 0 {
                s.power(status);
            }
        }
        if idle {
            let mut info = LASTINPUTINFO {
                cbSize: size_of::<LASTINPUTINFO>() as u32,
                dwTime: 0,
            };
            if unsafe { GetLastInputInfo(&mut info) } != 0 {
                // Compteur modulo 2^32. Écarter les dates futures ou ambiguës.
                let elapsed = unsafe { GetTickCount() }.wrapping_sub(info.dwTime);
                s.idle_seconds = (elapsed <= i32::MAX as u32).then_some(elapsed / 1000);
            }
        }
        self.evaluate_filtered(book, s, allowed)
    }

    #[cfg(test)]
    fn evaluate(&mut self, book: &Book, s: Sample) -> Vec<usize> {
        self.evaluate_filtered(book, s, |_| true)
    }

    fn evaluate_filtered(
        &mut self,
        book: &Book,
        s: Sample,
        allowed: impl Fn(&Rule) -> bool,
    ) -> Vec<usize> {
        let mut fired = Vec::new();
        self.previous.truncate(book.rules.len());
        for (i, rule) in book.rules.iter().enumerate() {
            let now = if rule.enabled && rule.valid() && allowed(rule) {
                rule.condition(&s)
            } else {
                None
            };
            if let Some((old, was)) = self.previous.get_mut(i) {
                if old != rule {
                    old.clone_from(rule);
                } else if *was == Some(false) && now == Some(true) {
                    fired.push(i);
                }
                *was = now;
            } else {
                self.previous.push((rule.clone(), now));
            }
        }
        fired
    }
}

fn foreground_window() -> Option<(usize, u32)> {
    let window = unsafe { GetForegroundWindow() };
    let mut pid = 0;
    if window.is_null() || unsafe { GetWindowThreadProcessId(window, &mut pid) } == 0 {
        return None;
    }
    Some((window as usize, pid))
}

impl Sample {
    // Un instantané par cycle. Une énumération incomplète ne prouve jamais une sortie.
    fn processes(&mut self, pid: Option<u32>) -> Option<()> {
        let here = session(std::process::id())?;
        crate::processes::visit(|entry| {
            let id = entry.th32ProcessID;
            let front = pid == Some(id);
            if front || !self.running.is_empty() {
                self.observe_process(front, &entry.szExeFile, || session(id).map(|s| s == here));
            }
            Some(())
        })
        .ok()?;
        Some(())
    }

    fn observe_process(
        &mut self,
        front: bool,
        raw: &[u16],
        same_session: impl FnOnce() -> Option<bool>,
    ) {
        let Some(end) = raw.iter().position(|&unit| unit == 0) else {
            // Sans fin de nom fiable, seules les présences confirmées restent certaines.
            for state in self.running.values_mut() {
                if *state == Some(false) {
                    *state = None;
                }
            }
            return;
        };
        // Un nom UTF-16 invalide ne peut correspondre à aucune règle Rust.
        let Ok(mut name) = String::from_utf16(&raw[..end]) else {
            return;
        };
        if name.is_ascii() {
            name.make_ascii_lowercase();
        } else {
            name = name.to_lowercase();
        }
        // Une présence confirmée suffit, sauf pour la fenêtre au premier plan.
        let watched = self.running.get_mut(&name).filter(|s| **s != Some(true));
        if !front && watched.is_none() {
            return;
        }
        let same = same_session();
        if let Some(state) = watched
            && same != Some(false)
        {
            *state = same;
        }
        if front && same == Some(true) {
            self.foreground = Some(name);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Action::*;
    use Trigger::*;

    fn rule(trigger: Trigger, value: &str, action: Action) -> Rule {
        Rule {
            name: String::new(),
            trigger,
            value: value.into(),
            action,
            enabled: true,
            program: Program::default(),
        }
    }

    fn test_book(rules: Vec<Rule>) -> Book {
        Book {
            name: String::new(),
            rules,
        }
    }

    #[test]
    fn rejects_paths_patterns_invalid_times_and_disallowed_actions() {
        for name in [
            "*.exe",
            "a/b.exe",
            r"a\b.exe",
            "C:game.exe",
            ".exe",
            "x.exe ",
            "x",
            "a\0.exe",
        ] {
            assert!(!rule(Start, name, Next).valid(), "{name}");
        }
        for i in [13, 15] {
            let old = rule(Foreground, "Grand jeu.EXE", Scene(i));
            assert!(old.valid() && old.retired(&Default::default()));
        }
        for action in [
            Scene(12),
            Scene(crate::studio::SCENES.len()),
            Media(0),
            Level(101),
        ] {
            assert!(!rule(Exit, "a.exe", action).valid());
        }
        assert!(rule(Clock, "23:59", Level(100)).valid());
        for time in ["24:00", "00:60", "1:23", "00:00:00", "01:+1", "é:45"] {
            assert!(!rule(Clock, time, Next).valid());
        }
        for value in ["", "0", "1.5", "+1", "4294967295"] {
            assert!(!rule(Idle, value, Next).valid());
        }
        assert!(rule(Shortcut, "9", Media(3)).valid());
        assert!(!rule(Shortcut, "1", Media(4)).valid());
        for key in ["0", "10", "01", "a"] {
            assert!(!rule(Shortcut, key, Next).valid());
        }
    }

    #[test]
    fn process_edges_ignore_initial_state_repeats_and_lost_observations() {
        let book = test_book(vec![
            rule(Start, "Game.EXE", Next),
            rule(Exit, "game.exe", Previous),
            rule(Foreground, "game.exe", Pause),
        ]);
        let mut matcher = Matcher::default();
        let mut poll = |name: Option<&str>| {
            matcher.evaluate(
                &book,
                Sample {
                    foreground: name.map(str::to_owned),
                    running: HashMap::from([("game.exe".into(), name.map(|n| n == "game.exe"))]),
                    ..Sample::default()
                },
            )
        };
        assert!(poll(Some("game.exe")).is_empty());
        assert!(poll(None).is_empty());
        assert!(poll(Some("othergame.exe")).is_empty());
        assert_eq!(poll(Some("game.exe")), [0, 2]);
        assert!(poll(Some("game.exe")).is_empty());
        assert_eq!(poll(Some("othergame.exe")), [1]);
        assert!(poll(Some("othergame.exe")).is_empty());
    }

    #[test]
    fn late_scans_never_create_an_edge_or_queue_more_work() {
        let book = test_book(vec![rule(Start, "game.exe", Next)]);
        let mut matcher = Matcher::default();
        let prepare = |m: &mut Matcher| m.prepare(&book, |_| true).unwrap();
        let poll = |m: &mut Matcher| m.poll(&book, |_| true);
        let (scan, tx) = prepare(&mut matcher);
        assert!(poll(&mut matcher).is_empty());
        assert!(matcher.prepare(&book, |_| true).is_none());
        tx.send(scan).unwrap();
        let observe = |m: &mut Matcher, running, delay| {
            let (mut scan, tx) = prepare(m);
            scan.sample.running.insert("game.exe".into(), Some(running));
            scan.started -= Duration::from_secs(delay);
            tx.send(scan).unwrap();
            poll(m)
        };
        assert!(observe(&mut matcher, false, 0).is_empty());
        assert!(observe(&mut matcher, true, 1).is_empty());
        assert!(observe(&mut matcher, true, 0).is_empty());
        assert!(observe(&mut matcher, false, 0).is_empty());
        assert_eq!(observe(&mut matcher, true, 0), [0]);
        let (scan, tx) = prepare(&mut matcher);
        drop(matcher);
        assert!(tx.send(scan).is_err());
    }

    #[test]
    fn process_observations_scope_uncertainty_to_matching_names() {
        let mut s = Sample::default();
        for name in ["game.exe", "tool.exe", "absent.exe"] {
            s.running.insert(name.into(), Some(false));
        }
        let game: Vec<_> = "Game.EXE\0".encode_utf16().collect();
        let tool: Vec<_> = "tool.exe\0".encode_utf16().collect();
        s.observe_process(false, &[0xd800, 0], || unreachable!());
        s.observe_process(false, &[0x78, 0], || unreachable!());
        s.observe_process(false, &game, || None);
        s.observe_process(false, &game, || Some(false));
        s.observe_process(true, &tool, || Some(true));
        assert_eq!(s.foreground.as_deref(), Some("tool.exe"));
        assert_eq!(s.running["game.exe"], None);
        assert_eq!(s.running["absent.exe"], Some(false));
        s.observe_process(false, &game, || Some(true));
        s.observe_process(false, &game, || unreachable!());
        s.observe_process(true, &game, || None);
        assert_eq!(s.foreground.as_deref(), Some("tool.exe"));
        s.observe_process(false, &[0x78], || unreachable!());
        assert_eq!(s.running["absent.exe"], None);
        assert_eq!(s.running["game.exe"], Some(true));
    }

    #[test]
    fn inactivity_and_clock_use_independent_edges_and_never_poll_shortcuts() {
        let book = test_book(vec![
            rule(Idle, "10", Pause),
            rule(Resume, "10", Scene(2)),
            rule(Clock, "12:34", Next),
            rule(Shortcut, "1", Media(0)),
            rule(Clock, "12:34", Media(1)),
        ]);
        let mut matcher = Matcher::default();
        let mut poll = |idle, minute: &str| {
            matcher.evaluate(
                &book,
                Sample {
                    idle_seconds: idle,
                    minute: Some(minute.into()),
                    ..Sample::default()
                },
            )
        };
        assert!(poll(Some(9), "12:33").is_empty());
        assert_eq!(poll(Some(10), "12:34"), [0, 2]);
        assert!(poll(Some(11), "12:34").is_empty());
        assert_eq!(poll(Some(0), "12:34"), [1]);
        assert!(poll(None, "12:35").is_empty());
        assert!(poll(Some(12), "12:35").is_empty());
    }

    #[test]
    fn rules_power_edges_ignore_missing_batteries_failures_and_initial_observations() {
        let book = test_book(vec![
            rule(Power, "AC", Next),
            rule(Power, "DC", Previous),
            rule(BatteryBelow, "20", Level(15)),
        ]);
        let mut matcher = Matcher::default();
        let mut sample = |ac, flag, percent| {
            let mut s = Sample::default();
            s.power(SYSTEM_POWER_STATUS {
                ACLineStatus: ac,
                BatteryFlag: flag,
                BatteryLifePercent: percent,
                ..Default::default()
            });
            matcher.evaluate(&book, s)
        };
        assert!(sample(1, 1, 50).is_empty());
        assert!(sample(0, 128, 0).is_empty());
        assert!(sample(0, 1, 15).is_empty());
        assert_eq!(sample(1, 1, 20), [0]);
        assert_eq!(sample(0, 2, 19), [1, 2]);
        assert!(sample(255, 255, 255).is_empty());
        assert!(sample(1, 1, 40).is_empty());
        assert!(sample(1, 1, 255).is_empty());
        assert!(sample(1, 2, 10).is_empty());
    }

    #[test]
    fn changed_or_reenabled_rule_requires_a_fresh_baseline() {
        let mut book = test_book(vec![rule(Clock, "12:33", Next)]);
        let mut matcher = Matcher::default();
        let mut poll = |book: &Book, minute: &str| {
            matcher.evaluate(
                book,
                Sample {
                    minute: Some(minute.into()),
                    ..Sample::default()
                },
            )
        };
        assert!(poll(&book, "12:34").is_empty());
        book.rules[0].value = "12:34".into();
        assert!(poll(&book, "12:34").is_empty());
        book.rules[0].enabled = false;
        assert!(poll(&book, "12:33").is_empty());
        book.rules[0].enabled = true;
        assert!(poll(&book, "12:34").is_empty());
        assert!(poll(&book, "12:35").is_empty());
        assert_eq!(poll(&book, "12:34"), [0]);
    }
}

#[cfg(test)]
mod sequences;
