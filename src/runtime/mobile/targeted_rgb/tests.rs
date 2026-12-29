//! Tests de la couleur ciblée : accord sur le PC, durée, reprise et retrait.
use super::*;
use crate::usb::Device;

fn mapped_fixture() -> Runtime {
    let mut p = profile::standalone(&[]);
    for zone in ["base", "pad"] {
        p.zones.insert(
            zone.into(),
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
    }
    let mut rt = Runtime::from_devices(p, Err(crate::backup::MISSING.into()), &[], vec![]);
    rt.rgb_fixture_epoch = Some(Arc::new(|| Some(1)));
    rt.apply_mobile(Action::Effect { index: 4 }).unwrap();
    rt.apply_mobile(Action::Color {
        scene: 4,
        rgb: [160, 0, 0],
        slot: 0,
    })
    .unwrap();
    rt.read_source().unwrap();
    rt.compose();
    rt.fetched = true;
    rt.settle = 0;
    rt.view.samples = rt.routed_frame();
    rt.view.mode.usb = 0b110;
    rt.view.active.extend(
        hardware::MODELS[1..3]
            .iter()
            .map(|(_, name)| (*name).into()),
    );
    rt
}

#[cfg(all(feature = "mobile-trust-rgb-owner", feature = "mobile-trust-panel-lab"))]
pub(crate) fn browser_rgb(
    epoch: u64,
) -> (
    TrustedStudio,
    std::thread::JoinHandle<()>,
    impl Fn() -> (usize, usize, Option<u8>),
) {
    let (ready, target) = mpsc::sync_channel(1);
    let worker = std::thread::spawn(move || {
        let mut runtime = mapped_fixture();
        runtime.view.source_epoch = epoch;
        runtime.output_epoch = epoch;
        runtime.rgb_fixture_epoch = Some(Arc::new(move || Some(epoch)));
        let (base, captured) = Output::capture_initialized(Device::Base, &runtime.view.samples);
        let (pad, sibling) = Output::capture_initialized(Device::Pad, &runtime.view.samples);
        runtime.outputs = vec![base, pad];
        let (tx, rx) = mpsc::channel();
        let sent = Arc::new(AtomicU64::new(0));
        let published = Arc::new(Mutex::new(runtime.published_view()));
        ready
            .send((
                TrustedStudio {
                    view: published.clone(),
                    control: Control::new(tx, sent.clone(), Arc::default()),
                },
                captured,
                sibling,
            ))
            .unwrap();
        while let Ok(Delivery { cmd, ticket, .. }) = rx.recv() {
            let Command::TargetedRgb(job) = cmd else {
                panic!("only fixture RGB jobs")
            };
            job.run(&mut runtime, &sent, ticket, || {});
            runtime.deliver(false).unwrap();
            *published.lock().unwrap() = runtime.published_view();
        }
    });
    let (target, writes, other) = target.recv().expect("isolated RGB renderer");
    let proof = move || {
        let writes = writes.lock().unwrap();
        (
            writes.len(),
            other.lock().unwrap().len(),
            writes.last().map(|report| report.data[14]),
        )
    };
    (target, worker, proof)
}

#[cfg(feature = "mobile-trust-panel-lab")]
#[tokio::test]
async fn local_native_rgb_permission_reaches_only_its_fake_output_over_http() {
    use crate::mobile_trust::RgbStep::*;
    for replace in [false, true] {
        let mut rt = mapped_fixture();
        rt.view.source_epoch = 1;
        rt.output_epoch = 1;
        let (output, report) = Output::capture_initialized(Device::Base, &rt.view.samples);
        let (sibling, unaffected) = Output::capture_initialized(Device::Pad, &rt.view.samples);
        rt.outputs.push(output);
        let mut sibling = Some(sibling);
        let published = Arc::new(Mutex::new(rt.published_view()));
        let (tx, rx) = mpsc::channel();
        let sent = Arc::new(AtomicU64::new(0));
        let control = Control::new(tx, sent.clone(), Arc::default());
        crate::mobile_trust::targeted_rgb_roundtrip(control, published.clone(), replace, |step| {
            if matches!(step, Work) {
                let Delivery {
                    cmd: Command::TargetedRgb(job),
                    ticket,
                    ..
                } = rx.try_recv().unwrap()
                else {
                    panic!("scoped RGB work expected")
                };
                job.run(&mut rt, &sent, ticket, || {});
            } else {
                assert!(matches!(rx.try_recv(), Err(mpsc::TryRecvError::Empty)));
            }
            if matches!(step, SceneChanged) {
                rt.view.source_generation += 1;
            }
            if let Some(sibling) = sibling.take() {
                rt.outputs.push(sibling);
            }
            rt.deliver(false).unwrap();
            *published.lock().unwrap() = rt.published_view();
        })
        .await;
        assert!(rx.try_recv().is_err());
        let records = report.lock().unwrap();
        assert_eq!(records.len(), 2, "one override and one restoration");
        assert_eq!(&records[0].data[14..17], &[80, 0, 0]);
        assert_eq!(&records[1].data[14..17], &[160, 0, 0]);
        assert!(unaffected.lock().unwrap().is_empty());
    }
}

#[test]
fn scope_one_ready_rgb_target_without_a_global_tick() {
    let mut rt = mapped_fixture();
    let until = || Instant::now() + Duration::from_secs(5);
    let fresh = || Arc::new(desktop::MobileAccess::loopback_fixture(1));
    rt.view.source_epoch = 1;
    rt.output_epoch = 1;
    assert!(LocalRgbApproval::confirm_locally(&rt, "base", fresh(), until(), None).is_none());
    let (base, ruby) = Output::capture_initialized(Device::Base, &rt.view.samples);
    let (pad, cobalt) =
        Output::capture_initialized(Device::Pad, &Frame::from([("pad".into(), vec![[10; 3]])]));
    rt.outputs = vec![base, pad];
    let (tx, rx) = mpsc::channel();
    let sent = Arc::new(AtomicU64::new(0));
    let control = Control::new(tx, sent.clone(), Arc::default());
    let capture = |rt: &mut Runtime, cancel: &str| {
        let desktop = fresh();
        let approval =
            LocalRgbApproval::confirm_locally(rt, "base", desktop.clone(), until(), None).unwrap();
        let permit = approval.permit.clone();
        let mut receipt = control
            .submit_rgb(approval, if cancel.is_empty() { 50 } else { 90 })
            .unwrap();
        let Delivery {
            cmd: Command::TargetedRgb(job),
            ticket,
            ..
        } = rx.try_recv().unwrap()
        else {
            panic!("typed RGB order expected")
        };
        let mut replacement = None;
        match cancel {
            "epoch" => rt.output_epoch += 1,
            "generation" => rt.view.source_generation += 1,
            "intent" => sent.store(1, Ordering::Release),
            "revoked-in-queue" => permit.revoke(),
            "replaced" => {
                let (new, reports) = Output::capture_initialized(Device::Base, &rt.view.samples);
                rt.outputs[0] = new;
                replacement = Some(reports);
            }
            _ => {}
        }
        job.run(rt, &sent, ticket, || {
            if cancel == "revoked-before-accept" {
                permit.revoke();
            }
            if cancel == "stop-at-handoff" {
                desktop.close();
            }
        });
        sent.store(0, Ordering::Release);
        rt.output_epoch = rt.view.source_epoch;
        assert!(replacement.is_none_or(|reports| reports.lock().unwrap().is_empty()));
        receipt.try_recv().unwrap()
    };
    assert_eq!(capture(&mut rt, ""), Ok(true));
    assert!(
        ruby.lock().unwrap().is_empty(),
        "queue only stages the role"
    );
    rt.deliver(false).unwrap(); // Only the next already planned tick may emit.
    rt.rgb_overlay.take().unwrap().approval.permit.revoke();
    assert_eq!(zone_level(&rt.look, "base"), 100, "no persistent Look edit");
    for stale in [
        "epoch",
        "generation",
        "intent",
        "revoked-in-queue",
        "revoked-before-accept",
        "stop-at-handoff",
        "replaced",
    ] {
        assert_eq!(capture(&mut rt, stale), Err(StatusError::Denied), "{stale}");
    }
    assert!(
        cobalt.lock().unwrap().is_empty(),
        "never visit the second controller"
    );
    let reports = ruby.lock().unwrap();
    assert_eq!(
        reports.len(),
        1,
        "one report, no initialization or resend after refusal"
    );
    assert_eq!(&reports[0].data[14..17], &[80, 0, 0]);
}

#[test]
fn next_local_tick_retains_only_the_live_zone_override() {
    for loss in [
        "revoke",
        "revoke during handoff",
        "local edit",
        "replacement",
        "epoch change",
        "native Stop",
        "epoch at restore",
        "desktop lost before sibling handoff",
        "temporary desktop loss on idle tick",
        "restore fails",
    ] {
        let mut rt = mapped_fixture();
        rt.view.source_epoch = 1;
        rt.output_epoch = 1;
        let (base, target) = Output::capture_initialized(Device::Base, &rt.view.samples);
        let (pad, sibling) =
            Output::capture_initialized(Device::Pad, &Frame::from([("pad".into(), vec![[10; 3]])]));
        rt.outputs = vec![base, pad];
        let (tx, rx) = mpsc::channel();
        let sent = Arc::new(AtomicU64::new(0));
        let control = Control::new(tx, sent.clone(), Arc::default());
        let desktop = Arc::new(desktop::MobileAccess::loopback_fixture(1));
        let until = Instant::now() + Duration::from_secs(5);
        let mut choice = control
            .select_local_rgb("base", desktop.clone(), until, None)
            .unwrap();
        let Delivery {
            cmd: Command::TargetedRgb(select),
            ticket,
            ..
        } = rx.try_recv().unwrap()
        else {
            panic!("local RGB selection expected")
        };
        select.run(&mut rt, &sent, ticket, || {});
        let approval = choice.try_recv().unwrap().unwrap();
        let command = |rt: &mut Runtime, approval, value| {
            let mut receipt = control.submit_rgb(approval, value).unwrap();
            let Delivery {
                cmd: Command::TargetedRgb(job),
                ticket,
                ..
            } = rx.try_recv().unwrap()
            else {
                panic!("typed RGB order expected")
            };
            job.run(rt, &sent, ticket, || {});
            receipt.try_recv().unwrap()
        };
        assert_eq!(command(&mut rt, approval.clone(), 50), Ok(true));
        if loss == "revoke" {
            let expired =
                LocalRgbApproval::confirm_locally(&rt, "base", desktop.clone(), until, Some(0..1))
                    .unwrap();
            assert!(matches!(
                control.submit_rgb(expired, 50),
                Err(StatusError::Denied)
            ));
            assert!(matches!(rx.try_recv(), Err(mpsc::TryRecvError::Empty)));
            assert_eq!(command(&mut rt, approval.clone(), 50), Ok(false));
            let other = LocalRgbApproval::confirm_locally(
                &rt,
                "pad",
                desktop.clone(),
                Instant::now() + Duration::from_secs(5),
                None,
            )
            .unwrap();
            assert_eq!(command(&mut rt, other, 40), Err(StatusError::Denied));
        }
        assert!(
            sibling.lock().unwrap().is_empty(),
            "no sibling I/O from the mobile order"
        );

        assert!(
            target.lock().unwrap().is_empty(),
            "no RGB I/O in job acceptance"
        );
        if loss == "temporary desktop loss on idle tick" {
            let observations = AtomicU64::new(0);
            rt.rgb_fixture_epoch = Some(Arc::new(move || {
                (observations.fetch_add(1, Ordering::Relaxed) != 1).then_some(1)
            }));
            assert_eq!(
                rt.deliver(false),
                Err("Bureau indisponible, sorties annulées.".into())
            );
            assert!(target.lock().unwrap().is_empty() && sibling.lock().unwrap().is_empty());
            rt.stop().unwrap();
            continue;
        }
        if loss == "desktop lost before sibling handoff" {
            let checks = AtomicU64::new(0);
            rt.rgb_fixture_epoch = Some(Arc::new(move || {
                (checks.fetch_add(1, Ordering::Relaxed) < 2).then_some(1)
            }));
            assert_eq!(
                rt.deliver(true),
                Err("Bureau indisponible, sorties annulées.".into())
            );
            assert_eq!(target.lock().unwrap().len(), 1);
            assert!(sibling.lock().unwrap().is_empty());
            rt.stop().unwrap();
            continue;
        }
        if loss == "revoke during handoff" {
            let authority = OutputAuthority::for_tick(&rt);
            RgbOverlay::on_tick_after(&mut rt, false, &authority, || desktop.close()).unwrap();
            assert_eq!(
                target.lock().unwrap().len(),
                1,
                "one report was already accepted"
            );
            let another = LocalRgbApproval::confirm_locally(
                &rt,
                "pad",
                Arc::new(desktop::MobileAccess::loopback_fixture(1)),
                Instant::now() + Duration::from_secs(5),
                None,
            )
            .unwrap();
            assert_eq!(
                command(&mut rt, another, 40),
                Err(StatusError::Denied),
                "cannot replace an older zone's pending local restore"
            );
            rt.deliver(false).unwrap();
            let reports = target.lock().unwrap();
            assert_eq!(reports.len(), 2);
            assert_eq!(&reports[1].data[14..17], &[160, 0, 0]);
            assert!(rt.rgb_overlay.is_none() && sibling.lock().unwrap().is_empty());
            continue;
        }
        rt.deliver(false).unwrap(); // Ordinary already planned tick writes the single zone.
        assert!(sibling.lock().unwrap().is_empty());
        rt.deliver(true).unwrap(); // A later normal render cannot replace the live override.
        assert_eq!(
            target.lock().unwrap().len(),
            1,
            "local tick erased the live override"
        );
        assert_eq!(
            sibling.lock().unwrap().len(),
            1,
            "local playback remains independent"
        );
        match loss {
            "revoke" => desktop.close(),
            "epoch change" => rt.output_epoch += 1,
            "native Stop" => rt.stop().unwrap(),
            "epoch at restore" => {
                desktop.close();
                let checks = AtomicU64::new(0);
                rt.rgb_fixture_epoch = Some(Arc::new(move || {
                    Some(1 + checks.fetch_add(1, Ordering::Relaxed))
                }));
            }
            "restore fails" => {
                desktop.close();
                let _ = std::panic::catch_unwind(|| {
                    let _guard = target.lock().unwrap();
                    panic!("synthetic driver failure");
                });
                assert_eq!(rt.deliver(false), Err("Collecteur indisponible".into()));
                assert!(rt.rgb_overlay.is_none());
                assert_eq!(target.lock().unwrap_err().into_inner().len(), 1);
                assert_eq!(sibling.lock().unwrap().len(), 1);
                continue;
            }
            "local edit" => {
                sent.store(1, Ordering::Release);
                rt.deliver(false).unwrap();
                assert_eq!(
                    target.lock().unwrap().len(),
                    1,
                    "defer stale local projection"
                );
                rt.view.completed = 1;
                rt.view.samples.get_mut("base").unwrap().fill([192, 0, 0]);
            }
            "replacement" => {
                let (new, observed) = Output::capture_initialized(Device::Base, &rt.view.samples);
                rt.outputs[0] = new;
                rt.deliver(false).unwrap();
                assert!(
                    observed.lock().unwrap().is_empty(),
                    "old scope touched the replacement"
                );
            }
            _ => unreachable!(),
        }
        if matches!(loss, "epoch change" | "epoch at restore") {
            assert_eq!(
                rt.deliver(false),
                Err("Bureau indisponible, sorties annulées.".into())
            );
            rt.stop().unwrap();
        } else {
            for _ in 0..2 {
                rt.deliver(false).unwrap();
            }
        }
        assert!(
            rt.rgb_overlay.is_none(),
            "even an idle tick discards the invalid scope"
        );
        let reports = target.lock().unwrap();
        assert_eq!(&reports[0].data[14..17], &[80, 0, 0]);
        if matches!(
            loss,
            "replacement" | "epoch change" | "native Stop" | "epoch at restore"
        ) {
            assert_eq!(
                reports.len(),
                1,
                "no restore to closed, replaced or stale targets"
            );
        } else {
            assert_eq!(
                reports.len(),
                2,
                "idle tick must restore local output without a global redraw"
            );
            let expected = if loss == "local edit" { 192 } else { 160 };
            assert_eq!(&reports[1].data[14..17], &[expected, 0, 0]);
        }
        assert_eq!(zone_level(&rt.look, "base"), 100);
    }
}
