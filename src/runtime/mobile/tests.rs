//! Tests des commandes du téléphone : droits, délais, état publié et historique.
use super::*;

#[test]
#[ignore = "disposable native projection and the one scoped preview command, stdin only"]
fn local_public_presentation_fixture() {
    use serde_json::json;
    use std::io::{BufRead, Read};
    if std::env::var("PRISME_TRUST_PRESENTATION_FIXTURE").as_deref() != Ok("1") {
        return;
    }
    #[derive(Deserialize)]
    #[serde(tag = "op", rename_all = "kebab-case", deny_unknown_fields)]
    enum Request {
        Catalogue { page: u8, query: String },
        Read,
        AllowSpeed,
        Revoke,
        Speed { scene: usize, value: u8 },
        Solid,
    }
    const EPOCH: u64 = 41;
    let mut engine = preview_lab::Engine::new();
    let run = |engine: &mut preview_lab::Engine, action, permit: &Arc<Permit>| -> Reply {
        let mut response = engine.control.submit(action, permit.clone())?;
        engine.apply(EPOCH);
        response.try_recv().expect("completed local action")
    };
    let setup = Arc::new(Permit::new(Instant::now() + Duration::from_secs(90), EPOCH));
    run(&mut engine, Action::Effect { index: 9 }, &setup).unwrap();
    run(
        &mut engine,
        Action::Speed {
            scene: 9,
            value: 63,
        },
        &setup,
    )
    .unwrap();
    let mut grant: Option<Arc<Permit>> = None;
    let mut enabled = false;
    let mut input = std::io::stdin().lock();
    let mut line = String::new();
    loop {
        line.clear();
        let bytes = input.by_ref().take(513).read_line(&mut line).unwrap();
        if bytes == 0 {
            break;
        }
        assert!(
            bytes <= 512 && line.ends_with('\n'),
            "bounded fixture input"
        );
        let reply = match serde_json::from_str(&line).expect("exact fixture request") {
            Request::Read => json!({
                "status": engine.snapshot().public_preview(),
                "previewSpeedAllowed": enabled && grant.as_ref().is_some_and(|p| Instant::now() < p.until)
            }),
            Request::Catalogue { page, query } => {
                assert!(query.len() <= 64);
                let (effects, next) = crate::mobile_studio::catalogue_page(page, &query, true)
                    .expect("fixture catalogue page");
                json!({"index":page,"query":query,"effects":effects,"next":next})
            }
            Request::AllowSpeed if grant.is_none() => {
                grant = Some(Arc::new(Permit::new(
                    Instant::now() + Duration::from_secs(90),
                    EPOCH,
                )));
                enabled = true;
                json!({"code":200})
            }
            Request::Revoke => {
                if let Some(permit) = &grant {
                    permit.revoke();
                }
                enabled = false;
                json!({"code":200})
            }
            Request::Speed { scene, value } => {
                let result = grant
                    .as_ref()
                    .ok_or(StatusError::Denied)
                    .and_then(|permit| run(&mut engine, Action::Speed { scene, value }, permit));
                match result {
                    Ok(receipt) => json!({"code":200,"status":receipt.public_preview()}),
                    Err(error) => json!({"code":error.status()}),
                }
            }
            Request::Solid => {
                run(&mut engine, Action::Effect { index: 4 }, &setup).unwrap();
                json!({"code":200})
            }
            Request::AllowSpeed => json!({"code":409}),
        };
        println!("PRISME_PRESENTATION {reply}");
    }
}

#[test]
fn confirmed_actions_change_the_real_render_without_opening_any_output() {
    let mut profile = profile::standalone(&[]);
    profile.brightness = 100;
    profile.zones.insert(
        "keyboard".into(),
        profile::Zone {
            x: 0.,
            y: 0.,
            sx: 1.,
            sy: 1.,
            degrees: 0.,
            enabled: true,
            count: 0,
        },
    );
    let mut rt = Runtime::from_devices(profile, Err(crate::backup::MISSING.into()), &[], vec![]);
    assert!(Snapshot::from_view(&rt.view).is_none());
    assert!(!View::default().permits_mobile(Scene::Screen, true));
    assert!(rt.view.permits_mobile(Scene::Screen, true));
    assert!(!rt.view.permits_mobile(Scene::Screen, false));
    rt.view.held.usb = 1;
    assert!(!rt.view.permits_mobile(Scene::Screen, true));
    rt.view.held = Mode::default();
    for scene in [Scene::Camera, Scene::Audio] {
        rt.look.scene = scene;
        assert!(matches!(
            rt.apply_mobile(Action::Effect { index: 4 }),
            Err(StatusError::Busy)
        ));
    }
    rt.look.scene = Scene::Screen;
    assert!(matches!(
        rt.apply_mobile(Action::Effect { index: 12 }),
        Err(StatusError::Invalid)
    ));
    let fixed = rt.apply_mobile(Action::Effect { index: 4 }).unwrap();
    assert_eq!(
        (fixed.scene, fixed.can_previous, fixed.can_next),
        (4, false, false)
    );
    let fixed = serde_json::to_value(fixed).unwrap();
    assert_eq!(
        fixed["parameters"],
        serde_json::json!({"speed":false,"colorCount":1,"orientation":false,"palettes":[]})
    );
    for no_op in [
        Action::Speed {
            scene: 4,
            value: 40,
        },
        Action::Orientation {
            scene: 4,
            vertical: true,
        },
        Action::Color {
            scene: 4,
            slot: 1,
            rgb: [0; 3],
        },
        Action::Palette { scene: 4, index: 0 },
    ] {
        assert!(matches!(rt.apply_mobile(no_op), Err(StatusError::Invalid)));
    }
    let shown = rt
        .apply_mobile(Action::Color {
            scene: 4,
            slot: 0,
            rgb: [160, 0, 0],
        })
        .unwrap();
    assert_eq!(
        (shown.colors[0], shown.output, shown.palette, shown.fps),
        ([160, 0, 0], "preview", None, None)
    );
    rt.view.fps_ready = true;
    rt.view.actual_fps = 47.5;
    assert_eq!(Snapshot::from_view(&rt.view).unwrap().fps, Some(47.5));
    rt.view.actual_fps = f32::NAN;
    assert_eq!(Snapshot::from_view(&rt.view).unwrap().fps, None);
    rt.apply_mobile(Action::Brightness { value: 64 }).unwrap();
    let dim = |value| Action::DeviceBrightness {
        id: "keyboard".into(),
        value,
    };
    assert!(matches!(rt.apply_mobile(dim(50)), Err(StatusError::Busy)));
    rt.view.mode.sdk = true;
    rt.view.sdk = vec!["Direct #1".into()];
    assert!(matches!(rt.apply_mobile(dim(50)), Err(StatusError::Busy)));
    rt.view.sdk = vec!["keyboard".into()];
    let snapshot = rt.apply_mobile(dim(100)).unwrap();
    assert!(
        snapshot
            .devices
            .iter()
            .any(|d| d.id == "keyboard" && d.active && d.kind == "openrgb")
    );
    rt.view.sdk.clear();
    rt.view.mode.sdk = false;
    let samples = |rt: &mut Runtime| {
        rt.read_source().unwrap();
        rt.compose();
        let mut frame = rt.routed_frame();
        rt.look.tune(&mut frame);
        frame
    };
    let (device, name) = hardware::MODELS[0];
    let (output, reports) = hardware::Output::capture_initialized(device, &samples(&mut rt));
    rt.outputs.push(output); // Inert sink; no real HID handle.
    rt.view.mode.usb = 1;
    rt.view.active.push(name.into());
    let (tx, rx) = mpsc::channel();
    let sent = Arc::new(AtomicU64::new(0));
    let control = Control::new(tx, sent.clone(), Arc::default());
    let view = Mutex::new(rt.view.clone());
    let mut revision = 0;
    for (value, allowed) in [(50, true), (90, false)] {
        let permit = Arc::new(Permit::new(
            Instant::now() + Duration::from_secs(3),
            rt.view.source_epoch,
        ));
        let mut reply = control.submit(dim(value), permit.clone()).unwrap();
        if !allowed {
            permit.revoke();
        }
        let Delivery {
            cmd: Command::Mobile(job),
            ticket,
            ..
        } = rx.try_recv().unwrap()
        else {
            panic!("mobile job expected");
        };
        assert_eq!(
            job.run(&mut rt, &sent, ticket, &mut revision, &view)
                .unwrap(),
            allowed
        );
        assert_eq!(reply.try_recv().unwrap().is_ok(), allowed);
        rt.view.samples = samples(&mut rt);
        rt.deliver(true).unwrap();
    }
    let readback = Snapshot::from_view(&view.lock().unwrap()).unwrap();
    assert!(
        readback
            .devices
            .iter()
            .any(|d| d.id == "keyboard" && d.active && d.brightness == 50)
    );
    assert_eq!((revision, rt.view.samples["keyboard"][0]), (1, [51, 0, 0]));
    let reports = reports.lock().unwrap();
    assert_eq!(reports.len(), 6); // One six-row frame, no reinitialization or second frame.
    assert_eq!(&reports[0].data[14..17], &[51, 0, 0]);
    rt.outputs.clear();
    assert!(rt.outputs.is_empty() && rt.sdk.is_none() && rt.lamp.is_none());
    #[cfg(feature = "mobile-trust-router")]
    {
        let (tx, rx) = mpsc::channel();
        let sent = Arc::new(AtomicU64::new(0));
        let control = Control::new(tx, sent.clone(), Arc::default());
        let apply = |rt: &mut Runtime, permit, value| -> Reply {
            let _reply = control.submit(Action::Brightness { value }, permit)?;
            let Delivery {
                cmd: Command::Mobile(job),
                ticket,
                ..
            } = rx.try_recv().unwrap()
            else {
                panic!("mobile job expected")
            };
            job.apply(rt, &sent, ticket, |_| true).0
        };
        let fresh = || Permit::new(Instant::now() + Duration::from_secs(3), 7);
        assert!(matches!(
            apply(
                &mut rt,
                Arc::new(fresh().with_grant_clock(0..u64::MAX, false)),
                42
            ),
            Err(StatusError::Denied)
        ));
        assert_eq!(rt.look.level, 64);
        let state = apply(&mut rt, Arc::new(fresh()), 64).unwrap();
        assert!(state.output == "active" && !state.devices.is_empty());
    }

    let back = || Action::Navigate {
        direction: Direction::Previous,
    };
    let forward = || Action::Navigate {
        direction: Direction::Next,
    };
    assert!(matches!(rt.apply_mobile(forward()), Err(StatusError::Busy)));
    let breathe = rt.apply_mobile(Action::Effect { index: 5 }).unwrap();
    assert!(breathe.parameters.speed && !breathe.parameters.orientation);
    assert_eq!(
        (
            breathe.parameters.color_count,
            breathe.parameters.palettes.len()
        ),
        (2, 7)
    );
    let palette = rt
        .apply_mobile(Action::Palette { scene: 5, index: 2 })
        .unwrap();
    assert_eq!((palette.palette, palette.colors), (Some(2), PALETTES[2].1));
    assert!(matches!(
        rt.apply_mobile(Action::Palette {
            scene: 5,
            index: u8::MAX
        }),
        Err(StatusError::Invalid)
    ));
    for (action, boundary, expected) in [
        (back(), back(), (4, false, true)),
        (forward(), forward(), (5, true, false)),
    ] {
        let state = rt.apply_mobile(action).unwrap();
        assert_eq!((state.scene, state.can_previous, state.can_next), expected);
        assert!(matches!(rt.apply_mobile(boundary), Err(StatusError::Busy)));
    }

    rt.apply_mobile(back()).unwrap();
    let mut local = rt.look.clone();
    local.scene = Scene::Gradient;
    rt.update_look(local, false, true, desktop::output_epoch())
        .unwrap();
    let gradient = Snapshot::from_view(&rt.view).unwrap();
    assert!(!gradient.parameters.speed && gradient.parameters.orientation && !gradient.can_next);
    let prior = rt.look.clone();
    assert!(matches!(
        rt.apply_mobile(Action::Palette { scene: 5, index: 0 }),
        Err(StatusError::Busy)
    ));
    assert_eq!(rt.look, prior);
    assert!(matches!(
        rt.apply_mobile(Action::Speed {
            scene: 3,
            value: 30
        }),
        Err(StatusError::Invalid)
    ));
    let chosen = rt
        .apply_mobile(Action::Navigate {
            direction: Direction::Random,
        })
        .unwrap();
    assert_ne!(chosen.scene, 3);
    assert!(crate::local_api::scenes().any(|(i, _)| i == chosen.scene));
    rt.apply_mobile(Action::Effect { index: 9 }).unwrap();
    let original = rt
        .apply_mobile(Action::Palette { scene: 9, index: 0 })
        .unwrap();
    assert_eq!(
        (original.palette, original.colors),
        (Some(0), [[4, 12, 91], [16, 235, 226]])
    );
    rt.apply_mobile(Action::Speed {
        scene: 9,
        value: 90,
    })
    .unwrap();
    rt.view.mobile.receipt = Some((3, 0));
    let mut seen = 0;
    let mut desk = Look::default();
    desk.opacity = 64;
    assert!(rt.view.reconcile_mobile(&mut desk, &mut seen));
    assert_eq!(
        (
            desk.scene,
            desk.opacity,
            desk.speed,
            desk.calibration["keyboard"].brightness,
            seen
        ),
        (rt.look.scene, 64, 90, 50, 3)
    );
    rt.view.mobile.receipt = Some((4, 0));
    rt.view.completed = 1;
    assert!(!rt.view.reconcile_mobile(&mut desk, &mut seen));

    assert!(
        rt.apply_mobile(Action::Pause { paused: true })
            .unwrap()
            .paused
    );
    let frozen = rt.view.mobile.frozen.expect("paused phase");
    assert_eq!(
        rt.visual_elapsed(),
        frozen.saturating_duration_since(rt.clock)
    );
    assert!(
        !rt.apply_mobile(Action::Pause { paused: false })
            .unwrap()
            .paused
    );
    rt.view.paused = true; // A phone cannot undo the local safety stop.
    assert!(matches!(
        rt.apply_mobile(Action::Pause { paused: false }),
        Err(StatusError::Busy)
    ));
}

#[test]
fn queue_is_single_flight_and_revocation_or_drop_refuses_before_commit() {
    let (tx, rx) = mpsc::channel();
    let sent = Arc::new(AtomicU64::new(0));
    let ctl = Control::new(tx, sent.clone(), Arc::new(AtomicBool::new(false)));
    let fresh = || Arc::new(Permit::new(Instant::now() + Duration::from_secs(3), 7));
    let receive = || match rx.recv_timeout(Duration::from_secs(2)).unwrap() {
        Delivery {
            cmd: Command::Mobile(job),
            ticket,
            ..
        } => (job, ticket),
        _ => panic!("mobile job expected"),
    };
    let permit = fresh();
    let result = ctl
        .submit(Action::Brightness { value: 40 }, permit.clone())
        .unwrap();
    assert!(matches!(
        ctl.submit(Action::Brightness { value: 41 }, permit.clone()),
        Err(StatusError::Busy)
    ));
    drop(receive().0);
    assert!(result.blocking_recv().is_err());
    permit.revoke();
    for denied in [&*permit, &Permit::new(Instant::now(), 7)] {
        assert_eq!(
            denied.commit::<()>(|_| true, || panic!("a denied job cannot commit")),
            Err(StatusError::Denied)
        );
    }
    let cancelled = ctl
        .submit(Action::Brightness { value: 42 }, fresh())
        .unwrap();
    drop(cancelled);
    let (job, _) = receive();
    let mut rt = Runtime::without_devices("Synthetic".into());
    assert!(matches!(
        job.apply(&mut rt, &sent, 0, |_| true).0,
        Err(StatusError::Denied)
    ));
    let mut look = Look::default();
    look.scene = Scene::Ocean;
    rt.update_look(look, false, false, desktop::output_epoch())
        .unwrap();
    let desktop = Arc::new(desktop::MobileAccess::simulated(7));
    let guarded = Arc::new(Permit::for_desktop(
        Instant::now() + Duration::from_secs(3),
        desktop.clone(),
    ));
    let _awaiting = ctl
        .submit(Action::Brightness { value: 43 }, guarded)
        .unwrap();
    let (job, ticket) = receive();
    assert!(!desktop.check(None));
    assert!(!desktop.check(Some(7)));
    assert!(matches!(
        job.apply(&mut rt, &sent, ticket, |_| true).0,
        Err(StatusError::Denied)
    ));
    assert_eq!(rt.look.level, 100);
    let _receipt = ctl
        .submit(Action::Brightness { value: 42 }, fresh())
        .unwrap();
    let (job, ticket) = receive();
    sent.fetch_add(1, Ordering::AcqRel); // A newer local edit must win, even before dispatch.
    assert!(matches!(
        job.apply(&mut rt, &sent, ticket, |_| true).0,
        Err(StatusError::Busy)
    ));
    assert_eq!(rt.look.level, 100);
    let mut history = History::default();
    for i in 0..40 {
        history.commit(
            if i % 2 == 0 {
                Scene::Aurora
            } else {
                Scene::Breathe
            },
            None,
            false,
        );
    }
    assert_eq!(history.scenes.len(), 32);
    let mut scene = Scene::Breathe;
    for _ in 0..31 {
        let (cursor, previous) = history.step(scene, Direction::Previous).unwrap();
        history.commit(previous, Some(cursor), true);
        scene = previous;
    }
    assert!(history.step(scene, Direction::Previous).is_none());
    let old = history.cursor;
    history.commit(Scene::Camera, None, true);
    assert_eq!(history.cursor, old);
    assert!(history.step(scene, Direction::Next).is_some());
    history.commit(scene, None, false); // An edit, not a new selection.
    assert!(history.step(scene, Direction::Next).is_some());
    history.commit(scene, None, true); // Explicit replay branches, without a duplicate step.
    assert!(history.step(scene, Direction::Next).is_none());
    for bad in [
        r#"{"kind":"palette","index":2}"#,
        r#"{"kind":"brightness","value":22,"device":"keyboard"}"#,
    ] {
        assert!(serde_json::from_str::<Action>(bad).is_err());
    }
}
