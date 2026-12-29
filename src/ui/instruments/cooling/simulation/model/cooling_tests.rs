//! Tests de la simulation : sources, délais, seuils et mélanges.
use super::*;
use serde_json::json;
fn latest(history: &VecDeque<Metrics>, now: u64, last: u64) -> Sample<'_> {
    Sample {
        metrics: history.back().unwrap(),
        history,
        now,
        last,
    }
}

fn gpu_history<const N: usize>(
    times: [Option<u64>; N],
    values: [Option<u32>; N],
) -> VecDeque<Metrics> {
    times
        .into_iter()
        .zip(values)
        .map(|(sampled_at, gpu_temp_c)| Metrics {
            sampled_at,
            gpu_temp_c,
            ..Default::default()
        })
        .collect()
}

fn cpu_reading(captured: u64, reported: u64, cpu: u32) -> Metrics {
    Metrics {
        sampled_at: Some(captured),
        board: crate::cooling::readings::decode(
            format!(r#"{{"unix_s":{reported},"cpu_temp_c":{cpu}}}"#).as_bytes(),
            reported,
        ),
        ..Default::default()
    }
}

fn readings(
    source: Source,
    sample: Sample<'_>,
    wave: Wave,
    window: i32,
    seconds: i32,
) -> Option<Vec<i32>> {
    let cfg = Program {
        wave,
        window,
        ..Default::default()
    };
    let response = Response {
        seconds,
        ..Default::default()
    };
    source.samples(0, Some(sample), cfg, response)
}

fn fixture() -> Cooling {
    Cooling {
        channels: vec![crate::cooling::Channel::default(); 3],
        settings: json!({(ROOT):{
            "Controls":[{"SelectedFanCurve":{"Name":"A"},"SelectedCommandStepUp":10,
                "SelectedCommandStepDown":5,"Calibration":[[0,0,false],[40,800,false],[100,2000,false]]},
                {"SelectedFanCurve":{"Name":"B"}},{}],
            "FanCurves":[{"Name":"A","HysteresisConfig":{"ResponseTimeUp":2,"ResponseTimeDown":3,
                "HysteresisValueUp":2,"HysteresisValueDown":4,"IgnoreHysteresisAtLimits":true}},{"Name":"B"}]
        }}),
        curves: vec![
            crate::cooling::Curve {
                name: "A".into(),
                points: vec![[0., 0.], [100., 100.]],
            },
            crate::cooling::Curve {
                name: "B".into(),
                points: vec![[0., 20.], [100., 80.]],
            },
        ],
        ..Default::default()
    }
}
fn control_fixture(index: usize) -> (Cooling, Simulation) {
    let data = fixture();
    let sim = Simulation::from_control(&data, index);
    (data, sim)
}
#[test]
fn feedback_holds_a_stable_load_and_slows_gradually_with_falling_temperature() {
    let cfg = Program {
        shape: Shape::Auto,
        load: 70,
        idle: 30,
        band: 10,
        step: 8,
        interval: 2,
        ..Default::default()
    };
    let mut control = Adaptive::new(50, 70);
    let trace = [70, 70, 70, 70, 69, 68, 67, 66, 67, 68, 72, 74].map(|t| control.next(cfg, t));
    assert_eq!(trace, [50, 50, 50, 50, 50, 50, 50, 46, 46, 54, 54, 62]);
}

#[test]
fn trigger_switches_only_after_an_uninterrupted_threshold_crossing() {
    let (data, mut sim) = control_fixture(1);
    sim.response.previous = 30;
    sim.response.seconds = 10;
    sim.response.rise = 2;
    sim.response.fall = 1;
    sim.source = Source::Gpu;
    sim.program = Program {
        shape: Shape::Trigger,
        idle: 35,
        load: 70,
        low: 20,
        high: 75,
        wave: Wave::History,
        ..Default::default()
    };
    let history = gpu_history(
        std::array::from_fn(|i| Some(191 + i as u64)),
        [70, 71, 60, 70, 70, 71, 52, 34, 33, 44].map(Some),
    );
    let sample = latest(&history, 200, 200);
    let preview = sim
        .preview(&Cooler::default(), &data, 1, Some(sample))
        .unwrap();
    assert_eq!(preview.trace, [40, 20, 20, 20, 20, 20, 75, 75, 75, 20, 20]);
}

#[test]
fn cooling_history_uses_capture_times_for_irregularly_spaced_board_readings() {
    let mut history: VecDeque<_> = [100, 102, 104, 106, 108]
        .into_iter()
        .map(|time| cpu_reading(time, time, 58))
        .collect();
    let read = |history: &VecDeque<Metrics>, age, now| {
        Source::Cpu.temperature(0, latest(history, now, 108).older(age))
    };
    for age in 0..5 {
        assert_eq!(read(&history, age, 108), Some(58));
    }
    let sample = latest(&history, 108, 108);
    assert_eq!(
        readings(Source::Cpu, sample, Wave::History, 1, 5),
        Some(vec![58; 5])
    );
    assert_eq!(read(&history, 5, 108), None);
    assert_eq!(read(&history, 0, 112), None);
    for invalid in [Some(99), Some(104), None] {
        history[0].sampled_at = invalid;
        assert_eq!(read(&history, 4, 108), None);
    }
}

#[test]
fn cooling_history_refuses_an_ambiguous_capture_clock() {
    let run = |times: [Option<u64>; 4], now| {
        let history = gpu_history(times, [0, 0, 8, 4].map(Some));
        readings(Source::Gpu, latest(&history, now, 100), Wave::History, 2, 3)
    };

    let valid = [94, 97, 99, 100].map(Some);
    assert_eq!(run(valid, 100), Some(vec![0, 4, 6]));
    assert_eq!(run(valid, 103), Some(vec![0, 4, 6]));
    for (name, times) in [
        ("duplicate", [94, 97, 97, 100]),
        ("reversed", [94, 97, 96, 100]),
        ("gap", [91, 97, 99, 100]),
        ("future", [94, 97, 101, 100]),
        ("wrong tail", [94, 97, 99, 101]),
    ] {
        assert_eq!(run(times.map(Some), 100), None, "{name}");
    }
    assert_eq!(run([Some(94), Some(97), None, Some(100)], 100), None);
    assert_eq!(run([Some(94), Some(97), Some(99), None], 100), None);
    assert_eq!(run(valid, 99), None, "clock moved backward");
    assert_eq!(run(valid, 104), None, "latest capture is stale");
}

#[test]
fn cooling_history_revalidates_the_latest_sensor_at_capture_time() {
    let reading = |captured, reported, cpu| Metrics {
        gpu_temp_c: Some(10),
        ..cpu_reading(captured, reported, cpu)
    };
    let mut history = VecDeque::from([reading(98, 97, 20), reading(100, 99, 0)]);
    let run = |history: &VecDeque<Metrics>, now, source, wave| {
        readings(source, latest(history, now, 100), wave, 1, 2)
    };
    for (source, expected, latest) in [(Source::Cpu, [20, 0], 0), (Source::Average, [15, 5], 5)] {
        assert_eq!(
            run(&history, 103, source, Wave::History),
            Some(expected.to_vec())
        );
        assert_eq!(run(&history, 104, source, Wave::History), None);
        assert_eq!(
            run(&history, 102, source, Wave::Step),
            Some(vec![latest; 2])
        );
        assert_eq!(run(&history, 103, source, Wave::Step), None);
    }
    for reported in [96, 101] {
        history[1] = reading(100, reported, 0);
        for source in [Source::Cpu, Source::Average] {
            assert_eq!(run(&history, 103, source, Wave::History), None);
        }
    }
}

#[test]
fn duration_average_is_clocked_and_leaves_the_old_draft_unchanged() {
    let (data, mut sim) = control_fixture(1);
    sim.program.wave = Wave::History;
    sim.program.window = 3;
    sim.source = Source::Gpu;
    sim.response.seconds = 2;

    let mut p = Cooler {
        view: FanView::Simulation(1),
        data: Some(data),
        sim_tab: 1,
        ..Default::default()
    };
    p.drafts.insert((0, 1), sim);
    let saved = serde_json::to_vec(&p.drafts[&(0, 1)]).unwrap();
    let temperatures = |p: &Cooler, live: Live<'_>| {
        sim.preview(p, p.data.as_ref().unwrap(), 1, live)
            .map(|v| v.temperatures)
    };
    let run = |p: &Cooler, times: [u64; 4], values, now| {
        let history = gpu_history(times.map(Some), values);
        temperatures(p, Some(latest(&history, now, 100)))
    };
    let values = [0, 40, 80, 40].map(Some);
    let regular = [97, 98, 99, 100];
    let irregular = [94, 97, 99, 100];
    assert_eq!(run(&p, regular, values, 100), Some(vec![40, 53]));
    assert_eq!(run(&p, irregular, values, 100), Some(vec![40, 53]));

    p.view = FanView::TimeAverage(1, 3);
    assert_eq!(run(&p, regular, values, 100), Some(vec![40, 53]));
    assert_eq!(
        run(&p, irregular, values, 100),
        None,
        "elapsed window has a gap"
    );
    for bad in [[97, 98, 98, 100], [97, 99, 98, 100], [97, 98, 101, 100]] {
        assert_eq!(run(&p, bad, values, 100), None);
    }
    let mut missing = values;
    missing[0] = None;
    assert_eq!(run(&p, regular, missing, 100), None);
    assert_eq!(run(&p, regular, values, 99), None);
    assert_eq!(run(&p, regular, values, 104), None);
    assert_eq!(temperatures(&p, None), None);
    assert_eq!(run(&p, regular, [Some(0); 4], 100), Some(vec![0, 0]));
    change(&mut p, 4718, 99).unwrap(); // A normal simulation edit must not reach the draft.
    change(&mut p, 4752, 2).unwrap();
    assert_eq!(run(&p, regular, values, 100), Some(vec![60, 60]));
    p.view.close_time_average();
    assert_eq!(run(&p, irregular, values, 100), Some(vec![40, 53]));
    assert_eq!(serde_json::to_vec(&p.drafts[&(0, 1)]).unwrap(), saved);
}
#[test]
fn cooling_replay_rejects_missing_history_and_averages_true_samples() {
    let (data, mut sim) = control_fixture(1);
    sim.response.seconds = 3;
    sim.program = Program {
        shape: Shape::Linear,
        idle: 0,
        load: 100,
        low: 0,
        high: 100,
        wave: Wave::History,
        window: 2,
        ..Default::default()
    };
    let p = Cooler::default();
    assert!(
        sim.preview(&p, &data, 1, None).is_none(),
        "fixed input is not a recording"
    );
    sim.source = Source::Gpu;
    let mut history = gpu_history([97, 98, 99, 100].map(Some), [35, 45, 75, 65].map(Some));
    let run = |h: &VecDeque<Metrics>, sim: Simulation| {
        let sample = latest(h, 100, 100);
        sim.preview(&p, &data, 1, Some(sample)).map(|v| v.trace)
    };
    assert_eq!(run(&history, sim), Some(vec![40, 40, 60, 70]));
    sim.program.offset = 10;
    sim.program.proportional = true;
    assert_eq!(run(&history, sim), Some(vec![40, 44, 66, 77]));
    history[1].gpu_temp_c = None;
    assert_eq!(run(&history, sim), None);
    history.pop_front();
    assert_eq!(run(&history, sim), None);
}

#[test]
fn cooling_sum_difference_and_proportional_sync_stay_in_bounds() {
    let (mut data, mut sim) = control_fixture(1);
    sim.values[1] = 100;
    sim.temp_b = 90;
    sim.second = Some(CurveRef::Imported(0));
    let p = Cooler::default();
    let base = |sim: Simulation, data: &Cooling| sim.preview(&p, data, 1, None).map(|v| v.base);
    for (mix, expected) in [(Mix::Sum, 100), (Mix::Difference, 0)] {
        sim.mix = mix;
        assert_eq!(base(sim, &data), Some(expected));
    }
    let legacy = serde_json::to_value(sim).unwrap();
    assert!(legacy.get("extra").is_none());
    let restored: Simulation = serde_json::from_value(legacy.clone()).unwrap();
    assert!(restored.mix == Mix::Difference);
    for (name, speed) in [("C", 100.), ("D", 20.)] {
        data.curves.push(crate::cooling::Curve {
            name: name.into(),
            points: vec![[0., speed], [100., speed]],
        });
        data.settings[ROOT]["FanCurves"]
            .as_array_mut()
            .unwrap()
            .push(json!({"Name":name}));
    }
    let mut draft = legacy;
    draft["mix"] = json!("Max");
    draft["extra"] = json!([{"Imported": 2}, null]);
    let run =
        |draft: &Json, data: &Cooling| base(serde_json::from_value(draft.clone()).ok()?, data);
    assert_eq!(
        run(&draft, &data),
        Some(100),
        "A/B plus a valid third graph"
    );
    draft["mix"] = json!("Mean");
    draft["extra"][1] = json!({"Imported": 3});
    assert_eq!(run(&draft, &data), Some(73)); // (80 + 90 + 100 + 20) / 4
    draft["mix"] = json!("Min");
    assert_eq!(run(&draft, &data), Some(20));
    draft["mix"] = json!("Difference");
    draft["source_b"] = json!("Fixed");
    draft["temp_b"] = json!(5);
    draft["extra"][0] = Json::Null; // 80 - 5 - 20
    assert_eq!(run(&draft, &data), Some(55));
    draft["mix"] = json!("Sum");
    draft["values"][1] = json!(0);
    assert_eq!(run(&draft, &data), Some(45)); // 20 + 5 + 20
    draft["values"][1] = json!(100);
    draft["mix"] = json!("Difference");
    draft["extra"][0] = json!({"Imported": 999});
    assert_eq!(run(&draft, &data), None);
    draft["extra"][0] = json!({"Imported": 2});
    for targets in [json!([{"Name":"C"}]), json!([{"Name":"D"}])] {
        data.settings[ROOT]["FanCurves"][2]["SelectedFanCurves"] = targets;
        data.settings[ROOT]["FanCurves"][3]["SelectedFanCurves"] = json!([{"Name":"C"}]);
        assert_eq!(run(&draft, &data), None); // self/back edge with point-looking payloads
    }
    for index in [2, 3] {
        data.settings[ROOT]["FanCurves"][index]["SelectedFanCurves"] = Json::Null;
    }
    assert_eq!(run(&draft, &data), Some(0));
    draft["extra"] = json!([{"Imported": 2}, {"Imported": 3}, {"Imported": 2}]);
    assert_eq!(run(&draft, &data), None); // Over the supported arity, never silently truncate.
    sim.mix = Mix::Follow;
    sim.leader = Some(0);
    sim.program.sync_offset = 20;
    for (proportional, expected) in [(true, 66), (false, 75)] {
        sim.program.sync_proportional = proportional;
        assert_eq!(base(sim, &data), Some(expected));
    }
}

#[test]
fn preview_interpolates_and_rejects_ambiguous_points_before_sampling() {
    let mut data = fixture();
    let book = local::Catalog::default();
    let id = CurveRef::Imported(0);
    data.curves[0].points = vec![[20., 0.], [40., 30.], [60., 70.]];
    let graph = id.graph(&data, &book).unwrap();
    let value = |t| graph.sample(t, Program::default(), None).unwrap();
    assert_eq!(
        [15, 20, 40, 50, 60, 80].map(value),
        [
            (0, true),
            (0, true),
            (30, false),
            (50, false),
            (70, true),
            (70, true)
        ]
    );
    for invalid in [
        vec![[40., 10.], [40., 20.]],
        vec![],
        vec![[f32::NAN, 0.], [40., 10.]],
        vec![[0., 0.], [40., f32::INFINITY]],
        vec![[0., 0.], [40., 101.]],
    ] {
        data.curves[0].points = invalid;
        assert!(id.graph(&data, &book).is_none());
    }
}

#[test]
fn cooling_rpm_graph_requires_an_unambiguous_inverse_calibration() {
    let mut data = fixture();
    data.curves[0].points.clear();
    data.settings[ROOT]["FanCurves"][0] = json!({
        "Name":"A", "CommandMode":1, "Points":["20,400","80,1600"]
    });
    let mut sim = Simulation::from_control(&data, 0);
    sim.values[1] = 50;
    let p = Cooler::default();
    assert_eq!(
        sim.preview(&p, &data, 0, None).map(|v| (v.duty(), v.rpm)),
        Some((50, Some(1000)))
    );
    for invalid in [
        json!([]),
        json!([[0, 0, false], [40, 800, true], [100, 2000, false]]),
        json!([
            [0, 0, false],
            [40, 1200, false],
            [70, 800, false],
            [100, 2000, false]
        ]),
        json!([[0, 0, false], [40, 800, false], [100, 900, false]]),
        json!([[0, 0, false], [40, 800, false], [40, 1000, false]]),
    ] {
        data.settings[ROOT]["Controls"][0]["Calibration"] = invalid;
        assert!(sim.preview(&p, &data, 0, None).is_none());
    }
    sim.custom = Some([500, 2500]);
    let result = sim.preview(&p, &data, 0, None).unwrap();
    assert_eq!((result.duty(), result.rpm), (25, Some(1000)));
}

#[test]
fn cooling_waves_hit_the_requested_peak_even_for_odd_durations_and_negative_deltas() {
    let mut cfg = Program {
        wave: Wave::Pulse,
        ..Default::default()
    };
    assert_eq!([1, 2, 3].map(|t| cfg.input(40, 70, t, 3)), [55, 70, 40]);
    assert_eq!(cfg.input(40, 70, 1, 1), 70);
    cfg.wave = Wave::Ramp;
    assert_eq!(cfg.input(40, -15, 4, 4), -15);
}

#[test]
fn cooling_program_handles_linear_flat_trigger_auto_and_filtered_temperature() {
    let (data, mut sim) = control_fixture(1);
    sim.response.seconds = 4;
    sim.response.previous = 30;
    sim.values[1] = 70;
    let run = |program: Json| {
        let mut raw = serde_json::to_value(sim).unwrap();
        raw["program"] = program;
        let plan: Simulation = serde_json::from_value(raw).unwrap();
        plan.preview(&Cooler::default(), &data, 1, None)
            .unwrap()
            .trace
    };
    let mut linear =
        json!({"shape":"Linear","idle":30,"load":70,"low":20,"high":100,"wave":"Ramp"});
    assert_eq!(run(linear.clone()), [40, 40, 60, 80, 100]);
    linear["window"] = json!(2);
    assert_eq!(run(linear), [40, 40, 50, 70, 90]);
    assert_eq!(run(json!({"shape":"Flat","flat":33})), [40, 33, 33, 33, 33]);
    let trigger = json!({"shape":"Trigger","idle":35,"load":65,"low":10,"high":80,"wave":"Pulse"});
    assert_eq!(run(trigger), [40, 10, 80, 80, 10]);
    let auto = json!({"shape":"Auto","idle":35,"load":65,"low":10,"high":80,"step":6,"interval":2});
    assert_eq!(run(auto), [40, 40, 46, 46, 52]);
}

#[test]
fn keeps_the_previous_duty_in_the_dead_band_and_releases_after_each_delay() {
    let (data, mut s) = control_fixture(0);
    s.response.seconds = 5;
    s.response.previous = 40;
    let preview = |s: Simulation| s.preview(&Cooler::default(), &data, 0, None).unwrap();
    for (temp, expected) in [
        (41, [40, 40, 40, 40, 40, 40]),
        (37, [40, 40, 40, 40, 40, 40]),
        (75, [40, 40, 40, 50, 60, 70]),
        (20, [40, 40, 40, 40, 35, 30]),
        (100, [40, 50, 60, 70, 80, 90]),
    ] {
        s.values[1] = temp;
        let result = preview(s);
        assert_eq!(result.trace, expected);
        assert_eq!(result.rpm, Some(expected[5] * 20));
    }
    s.response.ignore_limits = false;
    assert_eq!(preview(s).trace, [40, 40, 40, 50, 60, 70]);
    s.program.wave = Wave::Ramp;
    s.values[1] = 45;
    assert_eq!(preview(s).trace, [40, 40, 40, 40, 44, 44]);
    s.values[1] = 30;
    assert_eq!(preview(s).trace, [40, 40, 40, 40, 40, 35]);
}

#[test]
fn mixing_requires_both_samples_and_never_confuses_a_missing_cpu_with_zero() {
    let (data, mut s) = control_fixture(1);
    s.values[1] = 50;
    s.second = Some(CurveRef::Imported(0));
    s.source_b = Source::Cpu;
    let cooler = Cooler::default();
    let metrics = Metrics {
        board: crate::cooling::readings::decode(br#"{"unix_s":80,"cpu_temp_c":80}"#, 81),
        ..Default::default()
    };
    let history = VecDeque::new();
    let live = |now| {
        Some(Sample {
            metrics: &metrics,
            now,
            history: &history,
            last: now,
        })
    };
    let base =
        |sim: Simulation, sample: Live<'_>| sim.preview(&cooler, &data, 1, sample).map(|v| v.base);
    for (mode, expected) in [(Mix::Max, 80), (Mix::Min, 50), (Mix::Mean, 65)] {
        s.mix = mode;
        assert_eq!(base(s, None), None);
        assert_eq!(base(s, live(84)), None);
        assert_eq!(base(s, live(81)), Some(expected));
    }
    s.second = Some(CurveRef::Local(0));
    assert_eq!(base(s, live(81)), None);
}
#[test]
fn following_waits_for_the_leaders_sensor_instead_of_requesting_its_own_curve() {
    let data = fixture();
    let mut p = Cooler::default();
    let mut leader = Simulation::from_control(&data, 0);
    leader.source = Source::Cpu;
    leader.manual = false;
    let mut follower = Simulation::from_control(&data, 1);
    follower.mix = Mix::Follow;
    follower.leader = Some(0);
    follower.source = Source::Fixed;
    p.drafts.insert((0, 0), leader);
    assert!(follower.preview(&p, &data, 1, None).is_none());
    assert!(follower.missing_sensor(&p, &data, None) == Some(Source::Cpu));
    leader.manual = true;
    p.drafts.insert((0, 0), leader);
    follower.source = Source::Cpu;
    assert!(follower.missing_sensor(&p, &data, None).is_none());
    follower.leader = None;
    assert!(follower.missing_sensor(&p, &data, None).is_none());
}
#[test]
fn following_applies_local_limits_and_rejects_loops_and_missing_leaders() {
    let (data, mut s) = control_fixture(1);
    let mut p = Cooler::default();
    s.mix = Mix::Follow;
    s.response.seconds = 4;
    s.values[7] = 3;
    s.values[9] = 50;
    for id in [1, 3] {
        s.leader = Some(id);
        assert!(s.preview(&p, &data, 1, None).is_none());
    }
    s.leader = Some(0);
    assert_eq!(
        s.preview(&p, &data, 1, None).unwrap().trace,
        [40, 43, 43, 50, 50]
    );
    let mut leader = s;
    leader.leader = Some(1);
    p.drafts.insert((0, 0), leader);
    assert!(s.preview(&p, &data, 1, None).is_none());
}
#[test]
fn calibration_does_not_extrapolate_or_bridge_avoid_zones_and_boost_expires() {
    let cfg = json!([
        [20, 400, false],
        [40, 800, true],
        [60, 1200, false],
        [100, 2000, false]
    ]);
    for duty in [10, 38, 40] {
        assert_eq!(calibrated(&cfg, duty), None);
    }
    assert_eq!(calibrated(&cfg, 60), Some(1200));
    assert_eq!(calibrated(&cfg, 85), Some(1700));
    assert_eq!(
        calibrated(&json!([[20, 500, false], [20, 700, false]]), 20),
        None
    );
    let (data, mut s) = control_fixture(1);
    s.manual = true;
    s.values = [12, 60, 0, 10, 7, 25, 10, 0, 0, 100];
    s.response.seconds = 5;
    s.custom = Some([600, 1800]);
    let p = s.preview(&Cooler::default(), &data, 1, None).unwrap();
    assert_eq!(p.trace, [0, 10, 20, 25, 18, 12]);
    assert_eq!(p.rpm, Some(744));
}
