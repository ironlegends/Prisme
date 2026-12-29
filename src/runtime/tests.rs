//! Tests du moteur : ordre des commandes, sources, sorties et aperçu, sans matériel.
use super::*;
#[test]
fn a_stale_request_cannot_open_outputs_or_select_an_input() {
    let epoch = desktop::output_epoch().wrapping_sub(1);
    let mut rt = Runtime::without_devices(String::new());
    let mut audio = rt.look.clone();
    audio.scene = Scene::Audio;
    let opt = Command::Start(Mode::default(), false, Scene::Screen, None);
    for c in [
        Command::Select(Box::new(audio), true),
        opt,
        Command::Pair(Some(crate::govee::tests::binding())),
    ] {
        assert!(rt.prepare_delivery(&c, false, epoch));
        assert!(!rt.view.pending);
        assert_eq!(rt.view.mode, Mode::default());
        assert_eq!(rt.view.scene, Scene::Screen);
        assert!(rt.view.alert.is_some());
    }
    assert!(!rt.prepare_delivery(&Command::Pause, false, epoch));
    assert!(rt.view.paused);
}
#[test]
fn pairing_without_a_layout_stays_local_and_does_not_start_sync() {
    let mut rt = Runtime::without_devices(String::new());
    let mut b = crate::govee::tests::binding();
    b.device.sku = "H6008";
    rt.bind_lamp(Some(b));
    assert_eq!(rt.view.mode, Mode::default());
    assert!(rt.lamp.is_none() && !rt.view.permits_lamp(LampMode::Zones));
    assert!(rt.view.permits_lamp(LampMode::Solid));
    let json = serde_json::to_value(&rt.view).unwrap();
    assert!(json.get("paired").is_none() && !json.to_string().contains("10.0.0.3"));
    rt.view.mode.rope = LampMode::Solid;
    rt.view.brightness = 50;
    rt.pic.update(&vec![[200, 100, 0]; PIXELS]);
    rt.view.samples = rt.routed_frame();
    assert_eq!(rt.view.samples["govee"].len(), 1);
    assert!(rt.view.samples["govee"][0][0] <= 100 && rt.view.samples["govee"][0][0] > 0);
    rt.look.sampling.routes.insert(
        "govee".into(),
        crate::studio::sampling::Route {
            display: Some(rt.p.display + 1),
            delay_ms: 0,
        },
    );
    assert_eq!(rt.routed_frame()["govee"], [[0; 3]]);
    rt.view.patch = Some(crate::balance::Patch::new(
        "govee",
        crate::balance::Pattern::White,
        Instant::now(),
    ));
    #[cfg(feature = "mobile-trust-rgb-owner")]
    {
        rt.view.lights.muted = u32::MAX;
    }
    rt.compose_frame();
    rt.deliver(true).unwrap();
    assert_eq!(rt.view.samples["govee"], [[32; 3]]);
}
#[test]
fn even_a_passive_screen_preview_cannot_cross_a_desktop_boundary() {
    let mut rt = Runtime::without_devices(String::new());
    rt.view.source_epoch = desktop::output_epoch().wrapping_sub(1);
    rt.view.preview = Arc::new(vec![[1, 2, 3]]);
    rt.view.raw_preview = rt.view.preview.clone();
    let id = rt.view.source_generation;
    rt.release_inputs();
    assert!(rt.view.source_generation != id);
    assert_eq!(rt.view.source_epoch, desktop::output_epoch());
    assert!(rt.view.preview.is_empty() && rt.view.raw_preview.is_empty());
}
#[test]
fn a_missed_lock_invalidates_both_old_outputs_and_private_inputs_before_sampling() {
    let mut rt = Runtime::without_devices(String::new());
    let stale = desktop::output_epoch().wrapping_sub(1);
    rt.output_epoch = stale;
    rt.view.mode.usb = 1;
    rt.look.scene = Scene::Solid;
    assert_eq!(
        rt.tick().unwrap_err(),
        "Bureau indisponible, sorties annulées."
    );
    rt.view.mode = Mode::default();
    rt.look.scene = Scene::Audio;
    rt.private_epoch = stale;
    assert_eq!(
        rt.tick().unwrap_err(),
        "Bureau indisponible, sorties annulées."
    );
}
#[cfg(feature = "mobile-trust-rgb-owner")]
#[test]
fn lights_started_from_the_phone_survive_a_display_change() {
    let mut rt = Runtime::without_devices(String::new());
    let stale = desktop::output_epoch().wrapping_sub(1);
    rt.output_epoch = stale;
    rt.view.source_epoch = stale;
    rt.view.mode.usb = 1;
    rt.view.phone_outputs = true;
    rt.look.scene = Scene::Solid;
    rt.tick().unwrap();
    assert_eq!(rt.view.mode.usb, 1);
    assert_eq!(rt.output_epoch, rt.view.source_epoch);
    assert_ne!(rt.output_epoch, stale);
}
#[cfg(feature = "mobile-trust-rgb-owner")]
#[test]
fn a_dark_or_locked_pc_still_draws_the_brightness_and_the_scene_of_a_rule() {
    for away in [desktop::Away::Dark, desktop::Away::Locked] {
        let mut rt = Runtime::without_devices(String::new());
        rt.view.phone_outputs = true;
        rt.look.scene = Scene::Solid;
        rt.view.mode.rope = LampMode::Solid;
        rt.view.lights.muted = u32::MAX;
        rt.view.patch = Some(crate::balance::Patch::new(
            "govee",
            crate::balance::Pattern::White,
            Instant::now(),
        ));
        desktop::simulate(Some(away), || {
            rt.tick().unwrap();
            assert_eq!(rt.view.samples["govee"], [[0; 3]]);
            assert!(rt.view.patch.is_none());
            let before = rt.pic.pixels().to_vec();
            let mut look = rt.look.clone();
            look.level = 27;
            rt.apply(look.clone(), false, 0).unwrap();
            look.scene = Scene::Aurora;
            rt.apply(look, false, 0).unwrap();
            rt.tick().unwrap();
            assert!(rt.view.locked_lighting && rt.view.brightness == 27);
            assert_ne!(rt.pic.pixels(), before);
        });
    }
}
#[cfg(feature = "mobile-trust-rgb-owner")]
#[test]
fn a_start_from_the_pc_relights_what_the_phone_turned_off() {
    let off = LightMix {
        muted: u32::MAX,
        levels: [Some(40); crate::studio::ZONES.len()],
    };
    // La scène ne correspond pas : la demande s’arrête avant le moindre appareil.
    let start = Command::Start(Mode::default(), false, Scene::Solid, None);
    let (tx, rx) = mpsc::channel();
    for cmd in [Command::LightMask(off), start, Command::Close] {
        let epoch = desktop::output_epoch();
        tx.send(Delivery {
            id: 0,
            ticket: 0,
            cmd,
            epoch,
        })
        .unwrap();
    }
    let (view, zero) = (Mutex::new(View::default()), AtomicU64::new(0));
    let idle = AtomicU8::new(IDLE);
    control::worker(rx, &view, &zero, &idle, Scene::Screen, &zero).unwrap();
    let view = view.into_inner().unwrap();
    assert!(!view.phone_outputs);
    // Les luminosités réglées par appareil restent.
    assert_eq!(view.lights, LightMix { muted: 0, ..off });
}
#[test]
fn missing_optional_lamp_and_a_partial_device_set_are_normal_on_first_run() {
    let p = Runtime::without_devices(String::new()).p;
    let start = Runtime::from_devices(
        p.clone(),
        Err("Profil local profile.json absent".into()),
        &[],
        vec![],
    );
    assert_eq!(
        crate::i18n::tr(&start.view.info),
        "Local preview. No commands sent."
    );
    assert_eq!(start.view.mode, Mode::default());
    let err = Runtime::from_devices(p, Err("bad profile".into()), &[], vec![]);
    assert_eq!(err.view.info, "bad profile");
}
#[test]
fn patch_releases_even_when_a_static_screen_delivers_no_frames() {
    use crate::balance::{Patch, Pattern};
    let mut rt = Runtime::without_devices("test".into());
    let before = rt.view.mode;
    rt.view.paused = false;
    let t = Instant::now();
    let p = Some(Patch::new("keyboard", Pattern::White, t));
    rt.reference(p, t);
    assert!(rt.view.patch.is_none());
    rt.view.samples.insert("keyboard".into(), vec![[7; 3]]);
    rt.reference(p, t);
    assert!(rt.view.patch.is_some());
    rt.settle = 0;
    rt.expire_reference(t + Duration::from_secs(4));
    assert!(rt.view.patch.is_none() && rt.needs_composition());
    rt.reference(p, t + Duration::from_secs(4));
    assert!(rt.view.patch.is_none());
    rt.look.paint.set_off("keyboard", true);
    rt.reference(p, t);
    assert!(rt.view.patch.is_none());
    rt.look.paint.set_off("keyboard", false);
    rt.reference(p, t);
    rt.stop().unwrap();
    assert!(rt.view.patch.is_none());
    assert_eq!(before, rt.view.mode);
    assert!(rt.outputs.is_empty() && rt.lamp.is_none() && rt.sdk.is_none());
    assert!(Command::Reference(p).edit());
    assert!(Command::Reference(p).skip(true));
}
#[test]
fn lamp_can_be_skipped_without_changing_the_pc_targets() {
    for (usb, sdk) in [(1, false), (0, true), (31, true)] {
        let m = Mode {
            usb,
            gpu: sdk,
            ram: sdk,
            sdk,
            rope: LampMode::Solid,
        };
        assert_eq!(
            m.without_lamp(),
            Mode {
                usb,
                gpu: sdk,
                ram: sdk,
                sdk,
                ..Default::default()
            }
        );
        assert_eq!(
            m.available_without_conflict(&["govee.exe".into()]).unwrap(),
            m.without_lamp()
        );
        assert_eq!(m.available_without_conflict(&[]).unwrap(), m);
        assert!(
            m.available_without_conflict(&["signalrgb.exe".into(), "govee.exe".into()])
                .is_err()
        );
        if sdk {
            assert!(
                m.available_without_conflict(&["icue.exe".into(), "goveedesktop.exe".into()])
                    .is_err()
            );
        }
    }
    let lamp = Mode {
        rope: LampMode::Zones,
        ..Default::default()
    };
    assert!(
        lamp.available_without_conflict(&["goveedesktop.exe".into()])
            .is_err()
    );
}
#[test]
fn manual_power_off_keeps_the_same_sdk_frame_and_the_next_one() -> Result<(), String> {
    let (server, task) = crate::openrgb::tests::two_gpu_frames();
    let (light, peer) = crate::govee::tests::manual_off()?;
    let mut rt = Runtime::without_devices("essai local".into());
    rt.lamp = Some(light);
    rt.sdk = Some(RgbOutput::new(server)?);
    rt.view.mode = Mode {
        sdk: true,
        rope: LampMode::Zones,
        ..Default::default()
    };
    rt.view.samples.insert("govee".into(), vec![[9, 8, 7]; 10]);
    for i in [1, 2] {
        rt.view.samples.insert("gpu".into(), vec![[i, 2, 3]; 4]);
        rt.deliver(true)?;
        assert!(rt.lamp.is_none() && rt.view.mode.sdk && !rt.view.mode.rope.enabled());
        let start = Instant::now();
        while rt.view.sdk_stats.frames[0] < u64::from(i) && start.elapsed() < Duration::from_secs(2)
        {
            rt.deliver_workers(false)?;
            thread::yield_now();
        }
        assert_eq!(rt.view.sdk_stats.frames, [u64::from(i), 0, 0]);
    }
    task.join().unwrap();
    assert!(rt.view.lamp_issue.as_ref().unwrap().contains("éteinte"));
    assert!(rt.view.restoration.is_none());
    assert_eq!(
        peer.recv_from(&mut [0; 512]).unwrap_err().kind(),
        std::io::ErrorKind::WouldBlock
    );
    Ok(())
}
#[test]
fn lamp_disconnect_keeps_pc_running_and_preserves_fault_evidence() {
    for (usb, sdk) in [(1, false), (0, true), (31, true), (0, false)] {
        let mut rt = Runtime::without_devices("test".into());
        let m = Mode {
            usb,
            sdk,
            rope: LampMode::Zones,
            ..Default::default()
        };
        rt.view.mode = m;
        rt.view.active = vec!["USB".into()];
        rt.view.sdk = vec!["gpu".into()];
        rt.view.restoration = Some("Lampe à vérifier".into());
        rt.view.reconnecting = true;
        let result = rt.detach_lamp("Lampe éteinte".into());
        assert_eq!(result.is_ok(), usb != 0 || sdk);
        assert_eq!(rt.view.mode, m.without_lamp());
        assert_eq!(rt.view.active, ["USB"]);
        assert_eq!(rt.view.sdk, ["gpu"]);
        assert!(!rt.view.paused && !rt.view.reconnecting);
        assert!(rt.view.finish().is_err());
        assert!(
            rt.view
                .lamp_issue
                .as_deref()
                .is_some_and(|s| s.contains("éteinte"))
        );
    }
}
#[test]
fn minimizing_suspends_only_an_unobserved_preview() {
    let mut v = View::default();
    assert!(may_idle(IDLE, &v));
    for demand in [STATUS, PREVIEW, RAW] {
        assert!(!may_idle(demand, &v));
    }
    v.scene = Scene::Audio;
    assert!(!may_idle(IDLE, &v));
    v.scene = Scene::Screen;
    v.pending = true;
    assert!(!may_idle(IDLE, &v));
    v.pending = false;
    v.mode.usb = 1;
    assert!(!may_idle(IDLE, &v));
    v.mode.usb = 0;
    v.mode.sdk = true;
    assert!(!may_idle(IDLE, &v));
    v.mode.sdk = false;
    v.mode.rope = crate::govee::LampMode::Zones;
    assert!(!may_idle(IDLE, &v));
}
#[test]
fn rapid_edits_keep_the_last_value_and_stop_at_each_change_of_source_or_permission() {
    let edit = |scene, n, consent| {
        let mut look = Look::default();
        look.scene = scene;
        look.level = n;
        Command::Apply(Box::new(look), consent)
    };
    for boundary in [
        Command::Pause,
        Command::Preview,
        Command::Close,
        Command::Acknowledge,
        Command::Select(Box::default(), false),
        edit(Scene::Audio, 55, true),
        edit(Scene::Camera, 42, false),
        edit(Scene::Aurora, 55, false),
        edit(Scene::Screen, 10, true),
    ] {
        let (tx, rx) = mpsc::channel();
        let deliver = |ticket, cmd| Delivery {
            id: 7,
            ticket,
            cmd,
            epoch: 3,
        };
        tx.send(deliver(2, edit(Scene::Screen, 21, false))).unwrap();
        tx.send(deliver(3, edit(Scene::Screen, 87, false))).unwrap();
        tx.send(deliver(4, boundary)).unwrap();
        tx.send(deliver(5, edit(Scene::Screen, 5, false))).unwrap();
        let mut held = None;
        let Delivery { ticket, cmd, .. } =
            coalesce(deliver(1, edit(Scene::Screen, 25, false)), &rx, &mut held);
        assert_eq!(ticket, 3);
        assert!(matches!(cmd,Command::Apply(l,false) if l.level==87));
        assert_eq!(held.unwrap().ticket, 4);
        assert_eq!(rx.try_recv().unwrap().ticket, 5);
    }
}
#[test]
fn source_authorization_is_never_inferred_from_a_preset() {
    let audio = Scene::Audio;
    assert!(authorize(Scene::Screen, audio, false, false).is_err());
    assert!(authorize(Scene::Screen, audio, true, true).is_err());
    assert!(authorize(audio, audio, false, false).is_ok());
    assert!(authorize(audio, Scene::Screen, false, false).is_ok());
    assert!(authorize(Scene::Screen, Scene::Camera, true, false).is_err());
    let latest = AtomicU64::new(7);
    assert_eq!(revision(&latest, &Command::Apply(Box::default(), false)), 7);
    assert_eq!(revision(&latest, &Command::Pause), 8);
}
#[test]
fn stop_during_lamp_alert_releases_pc_even_if_preview_is_blocked() {
    for stale in [false, true] {
        let mut rt = Runtime::without_devices("test".into());
        rt.view.mode = Mode {
            usb: 31,
            sdk: true,
            ..Default::default()
        };
        rt.view.held = rt.view.mode;
        rt.view.active = vec!["USB".into()];
        rt.view.sdk = vec!["gpu".into()];
        rt.view.restoration = Some("Lampe à vérifier".into());
        assert!(rt.prepare_command(&Command::Preview, stale));
        assert!(rt.view.paused);
        assert!(rt.view.active.is_empty() && rt.view.sdk.is_empty());
        assert_eq!(rt.view.mode, Mode::default());
        assert_eq!(rt.view.held, Mode::default());
        assert!(rt.view.finish().is_err());
    }
}
#[test]
fn stopping_revokes_private_sources_even_if_queued_or_restore_is_blocked() {
    let warning = View {
        restoration: Some("État incertain".into()),
        ..Default::default()
    };
    for cmd in [Command::Pause, Command::Preview] {
        for stale in [false, true] {
            assert!(cmd.revoke_input());
            assert!(!cmd.skip(stale));
            let mut released = false;
            let blocked = before_dispatch(warning.blocks(&cmd), &cmd, stale, || released = true);
            assert!(released);
            assert_eq!(blocked, matches!(cmd, Command::Preview));
            assert!(warning.finish().is_err());
        }
    }
    let stale = Command::Start(Mode::default(), false, Scene::Screen, None);
    assert!(stale.skip(true));
    assert!(stale.expected(Scene::Camera).is_err());
    assert!(stale.expected(Scene::Screen).is_ok());
    let mut private = Look::default();
    private.scene = Scene::Audio;
    assert!(Command::Apply(Box::new(private), true).skip(true));
    assert!(!Command::Apply(Box::default(), false).skip(true));
}
#[test]
#[cfg_attr(feature = "mobile-studio-pilot", should_panic = "privée bloquée")]
fn reload_cannot_inherit_device_permissions_from_a_private_scene() {
    let build = |enabled| {
        Runtime::from_devices(
            Profile {
                fps: 24,
                display: 0,
                brightness: 100,
                smoothing: 0,
                blur: 0,
                warnings: vec![],
                zones: [(
                    "ram89".to_owned(),
                    profile::Zone {
                        x: 0.,
                        y: 0.,
                        sx: 1.,
                        sy: 1.,
                        degrees: 0.,
                        enabled,
                        count: 10,
                    },
                )]
                .into_iter()
                .collect(),
            },
            Err("Lampe retirée".into()),
            &[],
            vec![],
        )
    };
    for scene in [Scene::Audio, Scene::Screen] {
        let mut rt = build(true);
        rt.look.scene = scene;
        rt.view.scene = scene;
        assert_eq!(rt.view.sdk_profile, vec!["ram89"]);
        assert!(
            rt.reload(|| Err("Configuration inaccessible".into()))
                .is_err()
        );
        rt.reload(|| Ok(build(false))).unwrap();
        assert!(!rt.p.zones["ram89"].enabled);
        assert!(rt.view.sdk_profile.is_empty());
        assert!(rt.cfg.is_none());
        assert_eq!(rt.view.scene, scene);
        assert!(rt.view.active.is_empty());
        rt.release_inputs();
        assert_eq!(rt.view.scene, Scene::Screen);
        assert!(rt.view.preview.is_empty() && rt.view.samples.is_empty());
    }
}
#[test]
fn stale_alert_cannot_hide_a_pending_or_accepted_private_source() {
    let mut view = View {
        alert: Some("Alerte précédente".into()),
        completed: 14,
        ..Default::default()
    };
    let audio = Scene::Audio;
    view.scene = Scene::Screen;
    view.in_queue = view.completed != 15;
    assert_eq!(view.reconcile(audio), audio);
    view.in_queue = false;
    assert_eq!(view.reconcile(audio), Scene::Screen);
    view.scene = audio;
    assert_eq!(view.reconcile(Scene::Screen), audio);
    assert_eq!(view.reconcile(audio), audio);
}
#[test]
fn offline_preview_never_creates_an_output() {
    let mut rt = Runtime::without_devices("Profil absent".into());
    assert!(rt.view.info.contains("Aperçu seul"));
    assert!(rt.view.usb.is_empty() && rt.cfg.is_none() && rt.p.zones.is_empty());
    let mut look = rt.look.clone();
    look.scene = Scene::Solid;
    rt.apply(look, false, desktop::output_epoch()).unwrap();
    rt.read_source().unwrap();
    let first = rt.screen.pixels.clone();
    rt.reload(|| Ok(Runtime::without_devices(String::new())))
        .unwrap();
    rt.read_source().unwrap();
    assert_eq!(rt.screen.pixels, first);
    assert!(rt.view.active.is_empty());
    assert!(!rt.view.fps_ready);
    assert_eq!(rt.view.mode, Mode::default());
}
#[test]
fn usb_selection_cannot_activate_unknown_bits() {
    assert!(
        allowed(
            Mode {
                usb: 32,
                ..Mode::default()
            },
            &[]
        )
        .is_err()
    );
    assert!(
        allowed(
            Mode {
                usb: 4,
                ..Mode::default()
            },
            &[]
        )
        .is_ok()
    );
    assert!(
        allowed(
            Mode {
                usb: 2,
                ..Mode::default()
            },
            &["openrgb.exe".into()]
        )
        .is_err()
    );
    assert!(allowed(Mode::default(), &["openrgb.exe".into()]).is_ok());
}
#[test]
fn the_graphics_card_never_has_two_drivers() {
    let card = Mode {
        gpu: true,
        ..Default::default()
    };
    for owner in ["openrgb.exe", "precisionx_x64.exe", "signalrgb.exe"] {
        assert!(allowed(card, &[owner.into()]).is_err());
    }
    for owner in ["razerappengine.exe", "icue.exe", "govee.exe"] {
        assert!(allowed(card, &[owner.into()]).is_ok());
    }
    assert!(allowed(Mode { sdk: true, ..card }, &["openrgb.exe".into()]).is_ok());
}
#[test]
fn a_lost_graphics_card_leaves_the_other_outputs_running() {
    for alone in [false, true] {
        let (card, bus) = evga::tests::card();
        let mut rt = Runtime::without_devices("essai local".into());
        rt.card = Some(RgbOutput::card(card).unwrap());
        rt.view.mode = Mode {
            gpu: true,
            usb: u8::from(!alone),
            ..Default::default()
        };
        rt.view.active = vec![evga::NAME.into(), "USB".into()];
        rt.view.samples.insert("gpu".into(), vec![[7; 3]; 4]);
        let mut result = rt.deliver_workers(true);
        let start = Instant::now();
        while rt.view.gpu_frames == 0 && start.elapsed() < Duration::from_secs(2) {
            result = result.and_then(|()| rt.deliver_workers(false));
            thread::yield_now();
        }
        assert_eq!((result, rt.view.gpu_frames), (Ok(()), 1));
        assert!(rt.view.gpu_active() && rt.view.alert.is_none());
        bus.lock().unwrap().faults = usize::MAX;
        rt.view.samples.insert("gpu".into(), vec![[8; 3]; 4]);
        result = rt.deliver_workers(true);
        while rt.card.is_some() && start.elapsed() < Duration::from_secs(2) {
            result = result.and_then(|()| rt.deliver_workers(false));
            thread::yield_now();
        }
        assert_eq!(result.is_err(), alone);
        assert_eq!(rt.view.active, ["USB"]);
        assert_eq!(rt.view.alert.is_some(), !alone);
        // Seule, l’erreur arrête tout. Sinon la sélection peut être appliquée de nouveau.
        assert_eq!(rt.view.mode.gpu, alone);
        assert!(rt.stop().is_ok());
    }
}
#[test]
fn the_memory_never_has_two_drivers() {
    let memory = Mode {
        ram: true,
        ..Default::default()
    };
    for owner in [
        "openrgb.exe",
        "icue.exe",
        "signalrgb.exe",
        "signalrgbservice.exe",
    ] {
        assert!(allowed(memory, &[owner.into()]).is_err(), "{owner}");
        assert!(hardware::rival(owner), "{owner}");
    }
    for owner in ["razerappengine.exe", "precisionx_x64.exe", "govee.exe"] {
        assert!(allowed(memory, &[owner.into()]).is_ok(), "{owner}");
    }
    // Même choisi par la personne, OpenRGB lit ce bus quand il veut.
    assert!(
        allowed(
            Mode {
                sdk: true,
                ..memory
            },
            &["openrgb.exe".into()]
        )
        .is_err()
    );
}
#[test]
fn lost_memory_leaves_the_other_outputs_running() {
    let send = |rt: &mut Runtime, color, done: fn(&Runtime) -> bool| {
        for stick in &vengeance::STICKS {
            let colors = vec![[color; 3]; 10];
            rt.view.samples.insert(stick.key.into(), colors);
        }
        let (start, mut result) = (Instant::now(), rt.deliver_workers(true));
        while !done(rt) && start.elapsed() < Duration::from_secs(2) {
            result = result.and_then(|()| rt.deliver_workers(false));
            thread::yield_now();
        }
        result
    };
    for alone in [false, true] {
        let lost = Arc::new(AtomicU64::new(0));
        let state = lost.clone();
        let mut rt = Runtime::without_devices("essai local".into());
        let show = move |_, _: &[_]| match state.load(Ordering::Acquire) {
            0 => Ok(true),
            _ => Err("RAM".into()),
        };
        rt.memory = Some(RgbOutput::memory(3, show).unwrap());
        rt.view.mode = Mode {
            ram: true,
            usb: u8::from(!alone),
            ..Default::default()
        };
        rt.view.active = vengeance::STICKS.iter().map(|s| s.name.into()).collect();
        rt.view.active.push("USB".into());
        let first = send(&mut rt, 7, |rt| rt.view.ram_frames == [1; 2]);
        assert_eq!((first, rt.view.ram_frames), (Ok(()), [1; 2]));
        assert!(rt.view.ram_active() && rt.view.alert.is_none());
        lost.store(1, Ordering::Release);
        let last = send(&mut rt, 8, |rt| rt.memory.is_none());
        assert_eq!(last.is_err(), alone);
        assert_eq!(rt.view.active, ["USB"]);
        assert_eq!(rt.view.alert.is_some(), !alone);
        assert_eq!(rt.view.mode.ram, alone);
        assert!(rt.stop().is_ok());
    }
}
#[test]
fn the_signalrgb_service_only_takes_the_memory() {
    let service = vec!["signalrgbservice.exe".to_string()];
    let all = Mode {
        usb: 31,
        gpu: true,
        ram: true,
        rope: LampMode::Zones,
        sdk: true,
    };
    assert_eq!(
        all.available_without_conflict(&service),
        Ok(all.without_memory())
    );
    assert_eq!(
        all.available_without_conflict(&[service[0].clone(), "govee.exe".into()]),
        Ok(all.without_memory().without_lamp())
    );
    // L’app, elle, pilote tout.
    assert!(
        all.available_without_conflict(&["signalrgb.exe".into()])
            .is_err()
    );
    // Service lancé pendant la synchro.
    for alone in [false, true] {
        let mut rt = Runtime::without_devices("essai local".into());
        rt.memory = Some(RgbOutput::memory(3, |_, _| Ok(true)).unwrap());
        rt.view.mode = Mode {
            ram: true,
            usb: u8::from(!alone),
            ..Default::default()
        };
        rt.view.active = vengeance::STICKS.iter().map(|s| s.name.into()).collect();
        rt.view.active.push("USB".into());
        assert_eq!(rt.yield_to(vec![]), Ok(()));
        assert!(rt.memory.is_some() && rt.view.alert.is_none());
        assert_eq!(rt.yield_to(service.clone()).is_err(), alone);
        if !alone {
            assert!(rt.memory.is_none() && !rt.view.mode.ram);
            assert_eq!(rt.view.active, ["USB"]);
            assert_eq!(rt.view.alert, memory_conflict(&service));
            assert_eq!(rt.yield_to(vec![]), Ok(()));
            assert_eq!(rt.view.alert, None);
        }
        assert!(rt.stop().is_ok());
    }
}
#[test]
fn reject_second_openrgb_even_when_lamp_is_optional() {
    let running = vec!["openrgb.exe".to_string(), "openrgb.exe".to_string()];
    let sdk = Mode {
        sdk: true,
        ..Mode::default()
    };
    assert!(allowed(sdk, &running[..1]).is_ok());
    assert!(sdk.available_without_conflict(&running).is_err());
    assert!(allowed(Mode::default(), &running).is_ok());
}
#[test]
fn active_output_alert_survives_preview_recovery() {
    let mut v = View::default();
    v.interrupted("Lampe à vérifier".into(), true);
    v.interrupted("Veille".into(), false);
    v.recover();
    assert_eq!(v.alert.as_deref(), Some("Lampe à vérifier"));
    assert!(v.samples.is_empty());
}
#[test]
#[cfg_attr(feature = "mobile-studio-pilot", should_panic = "privée bloquée")]
fn switching_to_a_generated_preview_recovers_without_dismissing_alerts() {
    let mut rt = Runtime::without_devices(String::new());
    let failure = "Capture GDI indisponible";
    rt.view.interrupted(failure.into(), true);
    rt.view.restoration = Some("Rétablissement incertain".into());
    let mut look = rt.look.clone();
    let screen = rt.preview_source();
    let epoch = desktop::output_epoch();
    look.level = 80;
    rt.update_look(look.clone(), false, false, epoch).unwrap();
    assert_eq!(rt.preview_source(), screen);
    look.display = Some((rt.p.display + 1) % 16);
    rt.update_look(look.clone(), false, true, epoch).unwrap();
    assert_ne!(rt.preview_source(), screen);
    look.scene = Scene::Aurora;
    rt.update_look(look, false, true, epoch).unwrap();
    assert_eq!(rt.preview_source(), (Scene::Aurora, None));
    rt.update_capture_status(false);
    assert_eq!(rt.view.info, failure);
    assert!(!rt.fetched);
    let fresh = rt.read_source().unwrap();
    assert!(fresh);
    rt.update_capture_status(fresh);
    assert_eq!(
        rt.view.info,
        "Aperçu rétabli. Synchroniser réactive les sorties."
    );
    assert_eq!(rt.view.alert.as_deref(), Some(failure));
    assert!(rt.view.blocks(&Command::Preview));
    assert_eq!(rt.view.mode, Mode::default());
    assert_eq!(
        crate::i18n::english(failure),
        "GDI screen capture unavailable"
    );
}
#[test]
fn queued_stop_cannot_acknowledge_a_restoration_fault() {
    let mut view = View {
        restoration: Some("Rétablissement incertain".into()),
        ..Default::default()
    };
    assert!(view.blocks(&Command::Preview));
    assert!(view.blocks(&Command::Start(Mode::default(), true, Scene::Screen, None)));
    assert!(!view.blocks(&Command::Close));
    assert!(view.finish().is_err());
    view.acknowledge();
    assert!(!view.blocks(&Command::Preview));
    assert!(view.finish().is_ok());
}
#[test]
fn cancellation_invalidates_pending_start_but_not_brightness() {
    for cmd in [
        Command::Pause,
        Command::Close,
        Command::Preview,
        Command::Start(Mode::default(), false, Scene::Screen, None),
    ] {
        let latest = AtomicU64::new(0);
        let first = revision(
            &latest,
            &Command::Start(Mode::default(), false, Scene::Screen, None),
        );
        assert_eq!(
            first,
            revision(&latest, &Command::Apply(Box::default(), false))
        );
        assert_ne!(first, revision(&latest, &cmd));
    }
}
#[test]
fn concurrent_owner_always_blocks_usb() {
    let active = vec!["signalrgb.exe".into()];
    let req = Mode {
        usb: 31,
        rope: LampMode::Zones,
        ..Default::default()
    };
    assert!(allowed(req, &active).is_err());
    assert!(allowed(Mode::default(), &active).is_ok());
    for rope in [LampMode::Zones, LampMode::Solid] {
        assert!(
            allowed(
                Mode {
                    rope,
                    ..Default::default()
                },
                &active
            )
            .is_err()
        );
    }
    assert!(
        allowed(
            Mode {
                rope: LampMode::Zones,
                ..Default::default()
            },
            &["goveedesktop.exe".into()]
        )
        .is_err()
    );
    assert!(
        allowed(
            Mode {
                sdk: true,
                ..Default::default()
            },
            &active
        )
        .is_err()
    );
    assert!(allowed(req, &[]).is_ok());
}
#[test]
fn pause_only_retains_real_outputs_and_rechecks_a_dynamic_sdk_group() {
    let mut v = View::default();
    v.mode.usb = 0b11111;
    v.mode.rope = LampMode::Zones;
    (v.mode.gpu, v.mode.ram) = (true, true);
    v.active = vec![hardware::MODELS[1].1.into(), hardware::MODELS[4].1.into()];
    v.retain_for_pause();
    assert_eq!(v.held.usb, 0b10010);
    assert!(!v.held.gpu && !v.held.ram);
    v.active
        .extend([evga::NAME.into(), vengeance::STICKS[1].name.into()]);
    v.retain_for_pause();
    assert!(v.held.gpu && v.held.ram);
    assert_eq!(v.held.rope, v.mode.rope);
    v.mode.sdk = true;
    v.retain_for_pause();
    assert_eq!(v.held, Mode::default());
}
#[test]
fn motion_at_one_frame_per_second_can_react_to_the_previous_frame() {
    for mode in [crate::motion::Mode::Halo, crate::motion::Mode::Traces] {
        let mut rt = Runtime::without_devices(String::new());
        rt.pic = Picture::new(0, 0);
        rt.look.motion.mode = mode;
        rt.view.rate = 1;
        rt.screen.pixels.fill([30; 3]);
        rt.compose();
        for y in 28..68 {
            for x in 64..92 {
                rt.screen.pixels[y * 160 + x] = [240; 3];
            }
        }
        rt.clock = Instant::now() - Duration::from_millis(1030);
        rt.compose();
        assert!(rt.pic.pixels().iter().any(|c| c[1] > 50));
    }
}
#[test]
fn zero_speed_freezes_the_generator_but_not_edits_or_layers() {
    let mut rt = Runtime::without_devices(String::new());
    let mut look = rt.look.clone();
    look.scene = Scene::Sweep;
    look.layers.push(Default::default());
    for speed in [0, 0, 50] {
        look.speed = speed;
        look.first[0] += 1;
        rt.apply(look.clone(), false, desktop::output_epoch())
            .unwrap();
        assert!(rt.read_source().unwrap());
        rt.update_capture_status(true);
        rt.settle = 0;
        assert_eq!(rt.read_source().unwrap(), speed != 0);
        assert!(rt.needs_composition());
    }
}
#[test]
fn layers_only_animate_visible_moving_patterns_on_a_settled_source() {
    use crate::studio::layers::Layer;
    let mut rt = Runtime::without_devices(String::new());
    rt.look.scene = Scene::Solid;
    rt.look.speed = 0;
    assert!(!rt.needs_composition());
    for layer in [
        Layer {
            enabled: false,
            ..Layer::default()
        },
        Layer {
            opacity: 0,
            ..Layer::default()
        },
        Layer {
            speed: 0,
            ..Layer::default()
        },
        Layer {
            art: None,
            ..Layer::default()
        },
    ] {
        rt.look.layers.push(layer);
        assert!(!rt.needs_composition());
    }
    rt.look.layers.push(Layer::default());
    assert!(rt.needs_composition());
    rt.look.layers.clear();
    rt.look.overlay = Some(crate::art::Art::Dna);
    assert!(!rt.needs_composition());
    rt.look.speed = 1;
    assert!(rt.needs_composition());
}
#[test]
#[cfg_attr(feature = "mobile-studio-pilot", should_panic = "privée bloquée")]
fn constant_layers_reach_final_color_on_a_static_desktop_and_do_not_loop() {
    let mut rt = Runtime::without_devices(String::new());
    rt.screen.pixels.fill([0; 3]);
    rt.compose();
    let mut l = rt.look.clone();
    assert_eq!(l.scene, Scene::Screen);
    assert_eq!(rt.p.smoothing, 50);
    l.layers.push(crate::studio::layers::Layer {
        art: None,
        first: [255; 3],
        opacity: 100,
        ..Default::default()
    });
    for expected in [255, 0] {
        rt.apply(l.clone(), false, desktop::output_epoch()).unwrap();
        for i in 0..20 {
            if !rt.needs_composition() {
                break;
            }
            rt.compose();
            rt.settle = rt.settle.saturating_sub(1);
            if i == 1 {
                // Une correction d’intensité ne doit pas couper la transition.
                l.level -= 1;
                rt.apply(l.clone(), false, desktop::output_epoch()).unwrap();
            }
        }
        assert!(!rt.needs_composition());
        assert_eq!(rt.pic.pixels()[PIXELS / 2 + 80], [expected; 3]);
        l.layers.clear();
    }
}
#[test]
fn layers_compose_on_neutral_input_without_altering_the_source() {
    let mut rt = Runtime::without_devices(String::new());
    rt.pic = Picture::new(0, 0);
    rt.screen.pixels.fill([21; 3]);
    rt.look.layers.push(crate::studio::layers::Layer {
        art: None,
        first: [37; 3],
        opacity: 100,
        ..Default::default()
    });
    rt.compose();
    assert!(rt.pic.pixels().iter().all(|&p| p == [37; 3]));
    assert!(rt.screen.pixels.iter().all(|&p| p == [21; 3]));
}
#[test]
fn fixture_maps_the_generated_gradient_before_encoding_all_five_usb_models() {
    assert_eq!(Layout::new(&profile::standalone(&[])).count(), 0);
    let data = crate::cli(&["--fixture".into()]).unwrap();
    assert_eq!(data["samples"], 489);
    assert_eq!(data["usb_reports_encoded"], 30);
    let strip: Vec<Color> = serde_json::from_value(data["argb1"].clone()).unwrap();
    assert!(strip[0][0] < strip[39][0] && strip[0][1] > strip[39][1]);
    assert!(crate::cli(&["--fixture".into(), "--start".into()]).is_err());
}

#[test]
#[ignore = "briefly display two solid colors without enabling output"]
fn captures_injected_colors() -> Result<(), String> {
    use std::ptr::{null, null_mut};
    use windows_sys::{
        Win32::{Foundation::*, Graphics::Gdi::*, UI::WindowsAndMessaging::*},
        core::w,
    };
    struct Patch(HWND);
    impl Drop for Patch {
        fn drop(&mut self) {
            // SAFETY: cette fenêtre temporaire appartient au fil du test.
            unsafe {
                DestroyWindow(self.0);
            }
        }
    }
    if !desktop::unlocked() {
        return Err("Session inaccessible".into());
    }
    const SIZE: i32 = 120;
    // Par défaut, vérifier l’écran principal. Si un dialogue Windows le recouvre,
    // cibler explicitement l’autre écran sans agir sur le dialogue ni les réglages.
    let display = match std::env::var("PRISME_TEST_ECRAN").as_deref() {
        Ok("2") => 1,
        Ok("1") | Err(std::env::VarError::NotPresent) => 0,
        _ => return Err("PRISME_TEST_ECRAN doit valoir 1 ou 2".into()),
    };
    let [x, y, w, h] = *crate::capture::display_bounds()?
        .get(display as usize)
        .ok_or("Test display missing")?;
    let mut screen = Screen::new(display);
    screen.read()?;
    // SAFETY: affiche un petit carré sans focus, handles libérés dans ce fil.
    unsafe {
        let patch = Patch(CreateWindowExW(
            WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
            w!("STATIC"),
            w!("Prisme · étalonnage"),
            WS_POPUP,
            x + (w - SIZE) / 2,
            y + (h - SIZE) / 2,
            SIZE,
            SIZE,
            null_mut(),
            null_mut(),
            null_mut(),
            null(),
        ));
        if patch.0.is_null() {
            return Err("Could not create test pattern".into());
        }
        ShowWindow(patch.0, SW_SHOWNOACTIVATE);
        UpdateWindow(patch.0);
        let center = (crate::engine::HEIGHT / 2) * crate::engine::WIDTH + crate::engine::WIDTH / 2;
        for rgb in [[26u8, 161, 134], [54, 97, 175]] {
            let dc = GetDC(patch.0);
            let brush = CreateSolidBrush(u32::from_le_bytes([rgb[0], rgb[1], rgb[2], 0]));
            FillRect(
                dc,
                &RECT {
                    left: 0,
                    top: 0,
                    right: SIZE,
                    bottom: SIZE,
                },
                brush,
            );
            GdiFlush();
            DeleteObject(brush);
            ReleaseDC(patch.0, dc);
            let near = |c: Color| c.iter().zip(rgb).all(|(a, b)| a.abs_diff(b) < 6);
            let start = Instant::now();
            let mut found = false;
            while start.elapsed() < Duration::from_millis(1400) {
                thread::sleep(Duration::from_millis(35));
                if screen.read()? && near(screen.pixels[center]) {
                    found = true;
                    break;
                }
            }
            let reference = if display == 0 {
                let mut baseline = vec![[0; 3]; PIXELS];
                desktop::primary(&mut baseline)?;
                baseline[center]
            } else {
                // Le lecteur GDI de secours est réservé à l’écran principal.
                // Vérifier le centre de la mire secondaire directement sur le bureau.
                let dc = GetDC(null_mut());
                if dc.is_null() {
                    return Err("Desktop unavailable for GDI check".into());
                }
                let pixel = GetPixel(dc, x + w / 2, y + h / 2);
                ReleaseDC(null_mut(), dc);
                let [r, g, b, _] = pixel.to_le_bytes();
                [r, g, b]
            };
            println!(
                "Pattern {:?} · display {} · GDI={} · engine={} · source={} · {} ms",
                rgb,
                display + 1,
                near(reference),
                found,
                screen.name,
                start.elapsed().as_millis()
            );
            assert!(near(reference), "Pattern missing on selected display");
            assert!(found, "Engine does not track the display");
        }
    }
    Ok(())
}

#[test]
#[ignore = "requires the local profile and D3D11 output"]
fn real_profile_gpu_to_all_targets_without_io() -> Result<(), String> {
    let profile = profile::load(&hardware::inventory()?)?;
    let cfg = Config::load()?;
    assert_eq!(profile.zones.len(), 16);
    let layout = Layout::new(&profile);
    assert_eq!(layout.count(), 513);
    let source = Pattern::new(profile.display)?;
    let mut pic = Picture::new(profile.smoothing, profile.blur);
    let mut pixels = vec![[0; 3]; PIXELS];
    let mut frames = vec![];
    for i in 0..2 {
        source.frame(i, &mut pixels)?;
        pic.update(&pixels);
        let frame = layout.frame(&pic, Some(&cfg), 100);
        assert_eq!(frame.len(), 17);
        assert_eq!(encoded_count(&frame), 30);
        assert_eq!(frame["govee"].len(), 10);
        assert_eq!(frame["keyboard"].len(), 112);
        assert_eq!(frame["ram89"].len(), 10);
        assert_eq!(frame["gpu"].len(), 4);
        frames.push(frame);
    }
    for (key, values) in &frames[0] {
        assert_ne!(values, &frames[1][key], "Unchanged samples for {key}");
    }
    // Grille du poste, 4 px de flou. Référence indépendante par convolution
    // du damier avec des bords transparents, puis moyenne de chaque rectangle.
    // Le segment supérieur droit atteint 157 en vert, avant il valait 190
    // quand le filtre prolongeait artificiellement la dernière rangée.
    let rope = &frames[0]["govee"];
    let reference = [
        [27, 20, 13],
        [28, 22, 14],
        [85, 22, 14],
        [189, 22, 14],
        [189, 22, 14],
        [186, 37, 14],
        [184, 159, 13],
        [187, 161, 14],
        [135, 161, 14],
        [27, 157, 13],
    ];
    for (i, (got, want)) in rope.iter().zip(reference).enumerate() {
        assert!(
            got.iter().zip(want).all(|(a, b)| a.abs_diff(b) <= 2),
            "Zone {} · {got:?}, reference {want:?}",
            i + 1
        );
    }
    println!("17 groups, 523 colors and 30 USB reports per frame. All zones change.");
    Ok(())
}
