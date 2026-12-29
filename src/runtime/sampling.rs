//! Color routing and compensation. The default path has no secondary capture or history.
use super::*;
use crate::studio::sampling::Plan;
use std::collections::{BTreeMap, VecDeque};

#[cfg(test)]
#[path = "dual_display_test.rs"]
mod dual_display_test;

#[derive(Default)]
pub(super) struct Delays {
    lines: BTreeMap<String, VecDeque<(Instant, Vec<Color>)>>,
}
impl Delays {
    pub(super) fn forget_lamp(&mut self) {
        self.lines.remove("govee");
    }
    fn forget_missing(&mut self, plan: &Plan, missing: u16) {
        if missing != 0 {
            self.lines.retain(|key, _| {
                plan.routes
                    .get(key)
                    .is_some_and(|r| r.display.is_none_or(|n| missing & (1 << n) == 0))
            });
        }
    }
    pub(super) fn advance(
        &mut self,
        plan: &Plan,
        frame: &mut Frame,
        changed: bool,
        now: Instant,
    ) -> bool {
        let mut due = false;
        for (key, route) in &plan.routes {
            let Some(row) = frame.get_mut(key).filter(|_| route.delay_ms > 0) else {
                continue;
            };
            let queue = self.lines.entry(key.clone()).or_default();
            // A full queue may already contain a color due on this tick.
            while queue.get(1).is_some_and(|(deadline, _)| *deadline <= now) {
                queue.pop_front();
                due = true;
            }
            if changed && queue.back().is_none_or(|(_, prev)| prev != row) {
                // Keep the first value visible during warm-up. One half-second at 60 Hz
                // fits in 32 slots including current and incoming values.
                if queue.len() >= 32 {
                    queue.remove(1);
                }
                queue.push_back((
                    now + Duration::from_millis(u64::from(route.delay_ms)),
                    row.clone(),
                ));
            }
            if let Some((_, held)) = queue.front() {
                row.clone_from(held);
            }
        }
        due || changed
    }
}

use crate::studio::sampling::Quality;

fn primary_timeout(quality: Quality, additional: u16) -> u32 {
    // Adaptive measures work against the frame budget. The worker already paces
    // ticks, so an idle DXGI wait would only bias its estimate on static content.
    if additional == 0 && quality != Quality::Adaptive {
        10
    } else {
        0
    }
}

#[derive(Default)]
struct Adaptive {
    low: bool,
    late: u8,
    spare: u32,
}
impl Adaptive {
    fn record(&mut self, used: Duration, rate: u32) {
        let load = used.as_secs_f32() * rate as f32;
        if self.low {
            self.spare = if load < 0.38 {
                self.spare.saturating_add(1)
            } else {
                0
            };
            if self.spare >= rate * 5 {
                *self = Self::default();
            }
        } else {
            self.late = if load > 0.82 {
                self.late.saturating_add(1)
            } else {
                0
            };
            self.low = self.late >= 3;
        }
    }
}

struct Feed {
    capture: Screen,
    image: Picture,
    motion: crate::motion::Tracker,
    ready: bool,
}
impl Feed {
    fn new(n: u32, p: &Profile) -> Self {
        Self {
            capture: Screen::new(n),
            image: Picture::new(p.smoothing, p.blur),
            motion: Default::default(),
            ready: false,
        }
    }
}

#[derive(Default)]
pub(super) struct Bank {
    pub(super) fresh_dxgi: bool,
    feeds: BTreeMap<u32, Feed>,
    pub(super) delays: Delays,
    adaptive: Adaptive,
}

impl Bank {
    pub(super) fn reset_filters(&mut self, p: &Profile) {
        for feed in self.feeds.values_mut() {
            feed.image = Picture::new(p.smoothing, p.blur);
            feed.motion = Default::default();
        }
    }
    pub(super) fn fading(&self) -> bool {
        self.feeds.values().any(|f| f.ready && f.motion.fading())
    }
}

impl Runtime {
    fn fine(&self) -> bool {
        self.look.scene == Scene::Screen
            && !self.look.follows_motion()
            && match self.look.sampling.quality {
                Quality::Standard => false,
                Quality::Fine => true,
                Quality::Adaptive => !self.sampling.adaptive.low,
            }
    }
    pub(super) fn record_time(&mut self, used: Duration) {
        if self.look.sampling.quality == Quality::Adaptive && self.look.scene == Scene::Screen {
            self.sampling.adaptive.record(used, self.view.rate);
        }
    }

    pub(super) fn read_screens(&mut self) -> Result<bool, String> {
        let fine = self.fine();
        let plan = &self.look.sampling;
        let epoch = desktop::output_epoch();
        let mut needed = 0u16;
        let mut missing = 0u16;
        if self.look.scene == Scene::Screen {
            for (key, r) in &plan.routes {
                let Some(n) = r.display.filter(|&n| n != self.p.display) else {
                    continue;
                };
                if self.view.layout.points(key).is_empty()
                    && !(key == "govee" && (self.cfg.is_some() || self.single_lamp()))
                {
                    continue;
                }
                if plan.allowed(n, epoch) {
                    needed |= 1 << n;
                } else {
                    missing |= 1 << n;
                }
            }
        }
        self.sampling.feeds.retain(|n, _| needed & (1 << n) != 0);
        let hdr = self.look.scene == Scene::Screen && plan.hdr;
        self.screen.configure(fine, hdr);
        let mut fresh = self.screen.poll(primary_timeout(plan.quality, needed))?;
        self.sampling.fresh_dxgi = fresh && self.screen.name.starts_with("DXGI");
        self.view.fine = fine;
        let mut fp16 = if self.screen.using_fp16() {
            1u16.checked_shl(self.p.display).unwrap_or(0)
        } else {
            0
        };
        let mut remaining = needed;
        while remaining != 0 {
            let n = remaining.trailing_zeros();
            remaining &= remaining - 1;
            let feed = self
                .sampling
                .feeds
                .entry(n)
                .or_insert_with(|| Feed::new(n, &self.p));
            feed.capture.configure(fine, hdr);
            // Only the primary read may wait. Additional monitors are polled once per tick.
            match feed.capture.poll(0) {
                Ok(changed) => {
                    self.sampling.fresh_dxgi |= changed && feed.capture.name.starts_with("DXGI");
                    fresh |= changed;
                    feed.ready |= changed;
                }
                Err(_) => {
                    if feed.ready {
                        fresh = true;
                        feed.ready = false;
                        feed.image = Picture::new(self.p.smoothing, self.p.blur);
                        feed.motion = Default::default();
                    }
                }
            }
            if !feed.ready {
                missing |= 1 << n;
            } else if feed.capture.using_fp16() {
                fp16 |= 1 << n;
            }
        }
        self.sampling.delays.forget_missing(plan, missing);
        self.view.float_screens = fp16;
        fresh |= self.view.waiting_screens != missing;
        self.view.waiting_screens = missing;
        self.view.extra_screens = needed & !missing;
        Ok(fresh)
    }
    fn single_lamp(&self) -> bool {
        self.view.mode.rope == LampMode::Solid && self.cfg.is_none()
    }
    pub(super) fn routed_frame(&self) -> Frame {
        self.sample_frame(self.look.scene == Scene::Screen && !self.look.sampling.routes.is_empty())
    }
    pub(super) fn sample_frame(&self, screen: bool) -> Frame {
        let routes = &self.look.sampling.routes;
        let source = |key: &str| {
            if screen
                && let Some(n) = routes.get(key).and_then(|r| r.display)
                && n != self.p.display
            {
                return self
                    .sampling
                    .feeds
                    .get(&n)
                    .filter(|f| f.ready)
                    .map(|f| &f.image);
            }
            Some(&self.pic)
        };
        let level = self.view.brightness;
        let mut frame = self.view.layout.routed(source, self.cfg.as_ref(), level);
        // Même routage, mire et délai que les zones, avec un seul point pour la couleur unie.
        if self.single_lamp() {
            let rgb = source("govee").map_or([0; 3], |pic| {
                crate::engine::dim(pic.area([0, 0, 12, 9]), level)
            });
            frame.insert("govee".into(), vec![rgb]);
        }
        frame
    }
    pub(super) fn compose_screens(&mut self) {
        let seconds = self.clock.elapsed().as_secs_f32();
        let look = &self.look;
        let mut apply =
            |input: &[Color], motion: &mut crate::motion::Tracker, dest: &mut Picture| {
                let src = if look.follows_motion() {
                    self.tracked.copy_from_slice(input);
                    motion.render(&look.motion, self.view.rate, &mut self.tracked, seconds);
                    &self.tracked[..]
                } else {
                    input
                };
                compose_screen(look, seconds, src, &mut self.working, dest)
            };
        apply(&self.screen.pixels, &mut self.motion, &mut self.pic);
        for f in self.sampling.feeds.values_mut().filter(|f| f.ready) {
            apply(&f.capture.pixels, &mut f.motion, &mut f.image);
        }
    }
}

fn compose_screen(
    look: &Look,
    seconds: f32,
    src: &[Color],
    working: &mut Vec<Color>,
    dest: &mut Picture,
) {
    let layers = look.has_visible_layers();
    if !layers && look.grade.neutral() {
        dest.update(src);
        return;
    }
    working.resize(src.len(), [0; 3]);
    look.grade.process(src, working);
    if layers {
        look.compose_layers(seconds, working, None);
    }
    dest.update(working);
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::studio::sampling::Route;
    fn two_zones() -> Runtime {
        let mut p = profile::standalone(&[]);
        p.display = 0;
        p.brightness = 100;
        p.blur = 0;
        for key in ["gpu", "pad"] {
            p.zones.insert(
                key.into(),
                profile::Zone {
                    x: 0.,
                    y: 0.,
                    sx: 1.,
                    sy: 1.,
                    count: 0,
                    enabled: true,
                    degrees: 0.,
                },
            );
        }
        Runtime::from_devices(p, Err(crate::backup::MISSING.into()), &[], vec![])
    }
    #[test]
    fn layout_survives_color_edits_and_tracks_zone_moves_and_resets() {
        let mut rt = two_zones();
        let initial = rt.view.layout.clone();
        let mut look = rt.look.with_scene(Scene::Aurora);
        look.level = 50;
        look.smoothing = Some(27);
        rt.apply(look.clone(), false, desktop::output_epoch())
            .unwrap();
        assert!(Arc::ptr_eq(&initial, &rt.view.layout));
        assert_eq!(rt.p.smoothing, 27);
        look.move_center(rt.view.original.as_deref().unwrap(), "pad", [235., 88.]);
        rt.apply(look.clone(), false, desktop::output_epoch())
            .unwrap();
        assert_ne!(rt.view.layout.points("pad"), initial.points("pad"));
        assert_eq!(rt.view.layout.points("gpu"), initial.points("gpu"));
        look.reset_zone("pad", 0);
        rt.apply(look, false, desktop::output_epoch()).unwrap();
        assert_eq!(rt.view.layout.points("pad"), initial.points("pad"));
    }
    #[test]
    fn missing_zone_monitor_never_leaks_pixels_from_another_screen() {
        let mut rt = two_zones();
        rt.look.sampling = route(Some(1), 0);
        rt.pic.update(&vec![[144, 3, 5]; PIXELS]);
        let frame = rt.routed_frame();
        assert_eq!(frame["pad"], vec![[144, 3, 5]]);
        assert_eq!(frame["gpu"], vec![[0; 3]; 4]);
        let mut second = Feed::new(1, &rt.p);
        second.ready = true;
        second.image.update(&vec![[18, 58, 183]; PIXELS * 4]);
        rt.sampling.feeds.insert(1, second);
        let frame = rt.routed_frame();
        assert_eq!(frame["pad"], vec![[144, 3, 5]]);
        assert_eq!(frame["gpu"], vec![[18, 58, 183]; 4]);
        rt.park_preview();
        assert!(rt.sampling.feeds.is_empty());
    }
    fn route(display: Option<u32>, delay_ms: u16) -> Plan {
        let mut p = Plan::default();
        p.routes.insert("gpu".into(), Route { display, delay_ms });
        p
    }
    #[test]
    fn unplugging_or_revoking_a_monitor_immediately_discards_its_delayed_colors() {
        let mut plan = route(Some(1), 500);
        plan.routes.insert(
            "pad".into(),
            Route {
                display: None,
                delay_ms: 500,
            },
        );
        let start = Instant::now();
        let mut q = Delays::default();
        let mut frame = Frame::from([
            ("gpu".into(), vec![[9; 3]; 4]),
            ("pad".into(), vec![[13; 3]]),
        ]);
        q.advance(&plan, &mut frame, true, start);
        q.forget_missing(&plan, 2);
        frame.get_mut("gpu").unwrap().fill([0; 3]);
        frame.get_mut("pad").unwrap().fill([7; 3]);
        q.advance(&plan, &mut frame, true, start + Duration::from_millis(12));
        assert_eq!(frame["gpu"], vec![[0; 3]; 4]);
        assert_eq!(frame["pad"], vec![[13; 3]]);
    }
    #[test]
    fn idle_dxgi_wait_does_not_keep_adaptive_capture_in_low_resolution_at_60hz() {
        let mut quality = Adaptive::default();
        for _ in 0..3 {
            quality.record(Duration::from_millis(15), 60);
        }
        assert!(quality.low);
        for _ in 0..300 {
            let wait = primary_timeout(Quality::Adaptive, 0);
            quality.record(Duration::from_millis(3 + u64::from(wait)), 60);
        }
        assert!(!quality.low);
        assert_eq!(primary_timeout(Quality::Fine, 2), 0);
        assert_eq!(primary_timeout(Quality::Standard, 0), 10);
    }
    #[test]
    #[cfg_attr(feature = "mobile-studio-pilot", should_panic = "privée bloquée")]
    fn color_edits_preserve_delay_but_zero_level_and_new_sources_flush_it() {
        let mut rt = Runtime::without_devices(String::new());
        rt.look.sampling = route(None, 120);
        let mut frame = Frame::from([("gpu".into(), vec![[63; 3]; 4])]);
        let start = Instant::now();
        rt.sampling
            .delays
            .advance(&rt.look.sampling, &mut frame, true, start);
        for level in [79, 36] {
            let mut edited = rt.look.clone();
            edited.level = level;
            edited.grade.boost = 32;
            rt.apply(edited, false, desktop::output_epoch()).unwrap();
            frame.get_mut("gpu").unwrap().fill([level; 3]);
            rt.sampling.delays.advance(
                &rt.look.sampling,
                &mut frame,
                true,
                start + Duration::from_millis(100 - u64::from(level)),
            );
            assert_eq!(frame["gpu"], vec![[63; 3]; 4]);
        }
        let mut mute = rt.look.clone();
        mute.level = 0;
        rt.apply(mute, false, desktop::output_epoch()).unwrap();
        assert!(rt.sampling.delays.lines.is_empty());
        rt.look.level = 100;
        rt.sampling
            .delays
            .advance(&rt.look.sampling, &mut frame, true, start);
        let mut next = rt.look.clone();
        next.sampling = route(Some(1), 120);
        rt.apply(next, false, desktop::output_epoch()).unwrap();
        assert!(rt.sampling.delays.lines.is_empty());
    }
    #[test]
    fn a_full_delay_queue_keeps_the_latest_due_color() {
        let mut q = Delays::default();
        let plan = route(None, 500);
        let start = Instant::now();
        let mut frame = Frame::from([("gpu".into(), vec![[0; 3]; 4])]);
        for i in 0..=36u8 {
            frame.get_mut("gpu").unwrap().fill([i; 3]);
            let now = start + Duration::from_micros(u64::from(i) * 16_600);
            q.advance(&plan, &mut frame, true, now);
            assert_eq!(frame["gpu"][0], [i.saturating_sub(31); 3]);
        }
    }
    #[test]
    fn later_light_can_catch_up_after_capture_becomes_static() {
        let mut q = Delays::default();
        let p = route(None, 100);
        let start = Instant::now();
        let mut frame = Frame::from([
            ("gpu".into(), vec![[9; 3]; 4]),
            ("pad".into(), vec![[13; 3]]),
        ]);
        q.advance(&p, &mut frame, true, start);
        assert_eq!(frame["pad"], vec![[13; 3]]);
        frame.get_mut("gpu").unwrap().fill([27; 3]);
        q.advance(&p, &mut frame, true, start + Duration::from_millis(10));
        assert_eq!(frame["gpu"], vec![[9; 3]; 4]);
        assert!(!q.advance(&p, &mut frame, false, start + Duration::from_millis(109)));
        assert!(q.advance(&p, &mut frame, false, start + Duration::from_millis(110)));
        assert_eq!(frame["gpu"], vec![[27; 3]; 4]);
        assert!(!q.advance(&p, &mut frame, false, start + Duration::from_secs(8)));
    }
    #[test]
    fn per_screen_plan_never_grants_itself_access() {
        let mut plan = route(Some(1), 0);
        plan.permission = Some((41, 2));
        assert!(plan.allowed(1, 41));
        assert!(!plan.allowed(2, 41));
        assert!(!plan.allowed(1, 42));
        let payload = serde_json::to_string(&plan).unwrap();
        assert!(!payload.contains("permission"));
        let injected = payload.replace("\"routes\"", "\"permission\":[0,2],\"routes\"");
        assert!(serde_json::from_str::<Plan>(&injected).is_err());
    }
}

#[test]
fn adaptive_quality_uses_hysteresis_and_recovers_on_spare_capacity() {
    let mut a = Adaptive::default();
    for _ in 0..2 {
        a.record(Duration::from_millis(47), 20);
    }
    assert!(!a.low);
    a.record(Duration::from_millis(47), 20);
    assert!(a.low);
    for _ in 0..99 {
        a.record(Duration::from_millis(10), 20);
    }
    assert!(a.low);
    a.record(Duration::from_millis(10), 20);
    assert!(!a.low);
}
#[test]
fn hd_image_driven_layers_use_one_average_and_preserve_each_subpixel() {
    use crate::studio::layers::Layer;
    let mut look = Look::default();
    look.layers.push(Layer {
        art: None,
        first: [0, 200, 0],
        opacity: 100,
        links: vec![serde_json::from_str(r#"{"source":"Red","target":"Opacity"}"#).unwrap()],
        ..Default::default()
    });
    let mut input = vec![[0; 3]; 4 * PIXELS];
    for pair in input.as_chunks_mut::<2>().0 {
        pair[0] = [255, 0, 0];
    }
    let mut out = Picture::new(0, 0);
    compose_screen(&look, 0., &input, &mut Vec::new(), &mut out);
    for pair in out.pixels().as_chunks::<2>().0 {
        assert_eq!(pair[0][1], 100);
        assert_eq!(pair[1], [0, 100, 0]);
        assert!((127..=128).contains(&pair[0][0]));
    }
}
#[test]
fn fine_processing_stays_local_to_the_target_when_frames_are_reused() {
    let mut rt = Runtime::without_devices(String::new());
    rt.look.blur = Some(0);
    rt.look.grade.mirror = true;
    rt.look.level = 89;
    rt.screen.pixels = vec![[16; 3]; 4 * PIXELS];
    rt.screen.pixels[0] = [210; 3];
    rt.look.overlay = Some(crate::art::STYLES[0]);
    rt.look.opacity = 1;
    rt.pic = Picture::new(0, 0);
    rt.compose();
    assert_eq!(rt.pic.pixels().len(), 4 * PIXELS);
    assert!(rt.pic.pixels()[319][0] > 200);
    assert!(rt.pic.pixels()[318][0] < 25);
    assert!(rt.screen.pixels[0][0] == 210);
    let mut next = Look::default();
    next.scene = Scene::Solid;
    rt.apply(next, false, desktop::output_epoch()).unwrap();
    rt.read_source().unwrap();
    rt.compose();
    assert_eq!(rt.pic.pixels().len(), PIXELS);
}
