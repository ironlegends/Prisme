//! Tests des scènes, réglages, profils et corrections locales.
#[test]
fn shuffle_reaches_every_eligible_choice_and_skips_only_the_previous_one() {
    assert_eq!(ranked_choice(0, None, 7), None);
    assert_eq!(ranked_choice(1, Some(0), 7), Some(0));
    for previous in [None, Some(0), Some(1), Some(2), Some(3)] {
        let choices: Vec<_> = (0..3).filter(|i| Some(*i) != previous).collect();
        for (rank, &choice) in choices.iter().enumerate() {
            assert_eq!(ranked_choice(3, previous, rank), Some(choice));
        }
    }
}

#[test]
fn playlist_selection_survives_rename_and_never_reenables_camera() {
    let mut lib = Library::default();
    lib.set(0, "Matin", Look::default()).unwrap();
    let old = serde_json::to_vec(&lib).unwrap();
    let saved = Library::decode(&old).unwrap();
    assert!(saved.in_playlist(0));
    assert!(!saved.in_playlist(1));
    lib.toggle_playlist(0).unwrap();
    lib.rename(0, "Café").unwrap();
    assert!(lib.rename(0, "  ").is_err());
    let mut saved = Library::decode(&serde_json::to_vec(&lib).unwrap()).unwrap();
    let profile = saved.slots[0].as_ref().unwrap();
    assert_eq!(profile.name, "Café");
    assert_eq!(profile.look, Look::default());
    assert!(!saved.in_playlist(0));
    let look = Look {
        scene: Scene::Camera,
        ..Look::default()
    };
    saved.set(0, "Volontaire", look).unwrap();
    assert!(!saved.in_playlist(0));
    assert!(saved.toggle_playlist(0).is_err());
    saved.remove(0).unwrap();
    saved.set(0, "Nouveau", Look::default()).unwrap();
    assert!(saved.in_playlist(0));
    assert!(saved.remove(0).is_ok());
    assert!(saved.remove(0).is_err());
    assert!(saved.rename(usize::MAX, "Hors limites").is_err());
}

use super::*;
#[test]
fn dashboard_is_personal_but_never_enables_background_collection() {
    let mut look = Look::default();
    look.dashboard.items[1] = crate::history::Metric::Power;
    look.dashboard.sizes[1] = 6;
    look.dashboard.window = 3;
    assert!(look.valid());
    let mut data = serde_json::to_value(&look).unwrap();
    let restored: Look = serde_json::from_value(data.clone()).unwrap();
    assert_eq!(restored.dashboard, look.dashboard);
    data["dashboard"]["watch"] = true.into();
    assert!(serde_json::from_value::<Look>(data.clone()).is_err());
    data.as_object_mut().unwrap().remove("dashboard");
    let legacy: Look = serde_json::from_value(data).unwrap();
    assert_eq!(legacy.dashboard, Default::default());
    look.dashboard.sizes[0] = 0;
    assert!(!look.valid());
    look.dashboard.sizes[0] = 4;
    look.dashboard.window = 4;
    assert!(!look.valid());
}
#[test]
fn calibration_is_per_zone_and_preserves_neutral_colors() {
    let mut map = Frame::from([
        ("keyboard".into(), vec![[240, 0, 0], [70; 3]]),
        ("pad".into(), vec![[240, 0, 0]]),
    ]);
    let mut look = Look::default();
    look.calibration.insert(
        "keyboard".into(),
        Tint {
            hue: 120,
            brightness: 50,
            saturation: 100,
        },
    );
    look.tune(&mut map);
    assert_eq!(map["keyboard"], [[0, 120, 0], [35; 3]]);
    assert_eq!(map["pad"], [[240, 0, 0]]);
    assert!(look.valid());
    look.calibration.get_mut("keyboard").unwrap().hue = 181;
    assert!(!look.valid());
}
#[test]
fn audio_gain_is_local_to_each_band_and_old_profiles_stay_flat() {
    let look: Look = serde_json::from_str("{}").unwrap();
    assert_eq!(look.audio_gains, [100; 3]);
    let mut a = vec![[0; 3]; PIXELS];
    let mut b = a.clone();
    let mut look = Look {
        scene: Scene::Audio,
        visual: 5,
        ..look
    };
    look.equalizer([0.3; 16], &mut a);
    look.audio_gains = [0, 100, 200];
    look.equalizer([0.3; 16], &mut b);
    assert_eq!(b[0], [0; 3]);
    assert_eq!(a[80], b[80]);
    assert!(a[155][1] < b[155][1]);
    assert!(look.valid());
    look.audio_gains = [0, 201, 0];
    assert!(!look.valid());
}
#[test]
fn visualizers_are_silent_without_sound_and_follow_peaks() {
    let mut left = vec![[99; 3]; PIXELS];
    let mut peaks = [0.; 16];
    peaks[0..6].fill(0.98);
    for visual in 0..24 {
        let look = Look {
            scene: Scene::Audio,
            visual,
            ..Look::default()
        };
        look.equalizer([0.; 16], &mut left);
        assert!(left.iter().all(|p| *p == [0; 3]));
        look.equalizer(peaks, &mut left);
        assert!(left.iter().any(|p| *p != [0; 3]));
        assert!(
            left.chunks(WIDTH)
                .all(|r| r[100..].iter().all(|p| *p == [0; 3]))
        );
    }
}
fn imported() -> Profile {
    let z = Zone {
        x: 0.,
        y: 145.,
        sx: 13.,
        sy: 9.,
        degrees: 0.,
        enabled: true,
        count: 0,
    };
    Profile {
        fps: 20,
        display: 0,
        brightness: 80,
        smoothing: 50,
        blur: 4,
        zones: [("keyboard".into(), z)].into(),
        warnings: vec![],
    }
}
#[test]
fn mirror_changes_the_local_axis_not_the_device_or_the_imported_profile() {
    use crate::engine::{Layout, Picture};
    let p = imported();
    let mut look = Look::default();
    let mut picture = Picture::new(0, 0);
    let mut pixels = vec![[0; 3]; PIXELS];
    for (i, pixel) in pixels.iter_mut().enumerate() {
        *pixel = [(i % WIDTH) as u8, 0, 0];
    }
    picture.update(&pixels);
    let read =
        |l: &Look| Layout::oriented(&p, &l.mirrored).frame(&picture, None, 100)["keyboard"].clone();
    let normal = read(&look);
    look.mirrored.insert("keyboard".into());
    let flip = read(&look);
    assert_eq!(normal.len(), flip.len());
    assert!(normal[0][0] < flip[0][0]);
    assert!(normal[16][0] > flip[16][0]);
    assert_eq!(look.apply(&p).zones["keyboard"].x, 0.);
    assert!(look.valid());
    look.reset_zone("keyboard", 0);
    assert_eq!(normal, read(&look));
    for key in ["govee", "unknown"] {
        look.mirrored.clear();
        look.mirrored.insert(key.into());
        assert!(!look.valid())
    }
}
#[test]
fn blank_look_preserves_import_and_customization_preserves_eligibility() {
    let mut p = imported();
    let mut look = Look::default();
    let mut got = look.apply(&p);
    assert_eq!(got.blur, 4);
    assert_eq!(got.brightness, 80);
    assert_eq!(got.zones["keyboard"].y, 145.);
    look.move_center(&got, "keyboard", [90., 80.]);
    look.transform(&look.apply(&p), "keyboard", 1.2, 90.);
    look.blur = Some(0);
    p.zones.get_mut("keyboard").unwrap().enabled = false;
    got = look.apply(&p);
    let z = &got.zones["keyboard"];
    assert!(!z.enabled);
    assert_eq!(z.degrees, 90.);
    assert_eq!(got.blur, 0);
    let center = center(z, "keyboard");
    assert!((center[0] - 90.).abs() < 0.01 && (center[1] - 80.).abs() < 0.01);
    assert_eq!(p.zones["keyboard"].degrees, 0.);
    let mut p = imported();
    p.zones.clear();
    assert!(look.apply(&p).zones.is_empty());
}
#[test]
fn govee_resize_and_drag_never_leave_the_grid() {
    let mut look = Look::default();
    let original = [[10, 8, 2, 1]; 10];
    look.rope_edit(&original, 1, Some([-10., 500.]), [1, 3]);
    let moved = look.rope(&original);
    assert_eq!(moved[1], [0, 5, 3, 4]);
    assert_eq!(moved[0], original[0]);
    look.rope_edit(&original, 1, Some([320., 200.]), [-8, 0]);
    assert_eq!(look.rope(&original)[1], [11, 5, 1, 4]);
    look.rope_edit(&original, 40, None, [0, 0]);
    assert!(look.valid());
}
#[test]
fn scenes_are_deterministic_and_never_capture_or_inherit_an_image() {
    let mut a = vec![[33; 3]; PIXELS];
    let mut b = vec![[200; 3]; PIXELS];
    for scene in SCENES {
        if scene == Scene::Screen {
            continue;
        }
        let look = Look {
            scene,
            ..Look::default()
        };
        look.draw(1., &mut a);
        look.draw(1., &mut b);
        assert_eq!(a, b);
        #[cfg(feature = "mobile-trust-router")]
        if crate::local_api::public_scene(scene) {
            assert!(
                look.draw_public_thumbnail(1.)
                    .into_iter()
                    .enumerate()
                    .all(|(i, pixel)| {
                        let x = i % 12 * (WIDTH - 1) / 11;
                        let y = i / 12 * (HEIGHT - 1) / 5;
                        pixel == a[y * WIDTH + x]
                    }),
                "{scene:?}"
            );
        }
        look.draw(2.5, &mut b);
        assert_eq!(a != b, scene.animates(), "{scene:?}");
    }
}
#[test]
fn files_refuse_activation_fields_bad_names_and_invalid_geometry() {
    let mut file = Library::default();
    let mut look = Look::default();
    look.move_center(&imported(), "keyboard", [80., 90.]);
    file.set(1, "Mes aurores", look).unwrap();
    let bytes = serde_json::to_vec(&file).unwrap();
    let read = Library::decode(&bytes).unwrap();
    assert_eq!(read.slots[1].as_ref().unwrap().name, "Mes aurores");
    let mut v = serde_json::to_value(&file).unwrap();
    v["slots"][1]["look"]["usb"] = true.into();
    assert!(Library::decode(&serde_json::to_vec(&v).unwrap()).is_err());
    let mut v = serde_json::to_value(&file).unwrap();
    v["slots"][1]["look"]["places"]["keyboard"]["sx"] = (-0.5).into();
    assert!(Library::decode(&serde_json::to_vec(&v).unwrap()).is_err());
    assert!(file.set(2, "   ", Look::default()).is_err());
    assert!(file.set(3, "pas de case", Look::default()).is_err());
    assert!(Library::decode(&vec![0; 65_537]).is_err());
    assert!(
        !Look {
            fps: Some(0),
            ..Look::default()
        }
        .valid()
    );
    assert!(
        !Look {
            blur: Some(255),
            ..Look::default()
        }
        .valid()
    );
}
#[test]
fn portable_profile_cannot_embed_an_action_or_a_device_permission() {
    let mut look = Look {
        scene: Scene::Timeline,
        dial: Some(5),
        theme: Some(4),
        ..Default::default()
    };
    look.grade.crop = [0, 10, 100, 80];
    look.overlay = Some(crate::art::Art::Eclipse);
    let item = Saved {
        name: "Cinéma".into(),
        look,
    };
    let buf = serde_json::to_vec(&item).unwrap();
    assert_eq!(Saved::decode(&buf).unwrap().look, item.look);
    let mut packet: serde_json::Value = serde_json::from_slice(&buf).unwrap();
    for path in ["usb", "wake", "run", "macro", "consent"] {
        packet["look"][path] = true.into();
        assert!(Saved::decode(&serde_json::to_vec(&packet).unwrap()).is_err());
        packet["look"].as_object_mut().unwrap().remove(path);
    }
    packet["look"]["dial"] = 6.into();
    assert!(Saved::decode(&serde_json::to_vec(&packet).unwrap()).is_err());
}
#[test]
fn historical_display_fields_round_trip_without_affecting_lighting_profiles() {
    let bytes = include_bytes!("../../tools/tests/fixtures/legacy-display-fixture.test.json");
    let lib = Library::decode(bytes).unwrap();
    let input: serde_json::Value = serde_json::from_slice(bytes).unwrap();
    let before = lib.startup.as_deref().unwrap();
    assert_eq!(before.scene, Scene::Aurora);
    assert_eq!(before.dial, Some(5));
    let mut edited = before.clone();
    edited.level = 64;
    let edited = serde_json::to_value(edited).unwrap();
    for key in ["dial", "theme"] {
        assert_eq!(edited[key], input["startup"][key]);
    }
    assert_eq!(edited["face"]["blocks"], input["startup"]["face"]["blocks"]);
    let saved = lib.profile(0).unwrap();
    assert_eq!(saved.look.scene, Scene::Solid);
    assert_eq!(
        saved.look.face.as_ref().unwrap().layout,
        crate::face::Layout::Banner
    );
    assert_eq!(lib.profile(1).unwrap().look.scene, Scene::Screen);
    let empty = serde_json::to_value(Look::default()).unwrap();
    assert!(
        ["face", "dial", "theme"]
            .iter()
            .all(|key| empty.get(*key).is_none())
    );
}

#[test]
fn startup_has_no_implicit_source_grants_and_legacy_collections_still_load() {
    let old = Library::decode(br#"{"version":1,"slots":[null,null,null]}"#).unwrap();
    assert!(old.startup.is_none());
    let mut lib = old;
    for scene in [
        Scene::Camera,
        Scene::Audio,
        Scene::Screen,
        Scene::Art(crate::art::Art::Mist),
    ] {
        lib.startup = Some(Arc::new(Look {
            scene,
            ..Default::default()
        }));
        assert_eq!(
            Library::decode(&serde_json::to_vec(&lib).unwrap()).is_ok(),
            !scene.needs_consent()
        );
    }
}
#[test]
fn compositing_applies_on_fresh_input_and_has_an_explicit_zero() {
    let mut look = Look {
        overlay: Some(crate::art::Art::Dna),
        opacity: 0,
        ..Default::default()
    };
    let source = vec![[60, 90, 120]; PIXELS];
    let mut frame = source.clone();
    look.overlay(1., &mut frame);
    assert_eq!(frame, source);
    look.opacity = 40;
    let mut all = std::collections::HashSet::new();
    for i in 0..4 {
        look.blend_mode = i;
        let mut out = source.clone();
        look.overlay(1., &mut out);
        assert!(out != source && all.insert(out));
    }
    look.blend_mode = 4;
    assert!(!look.valid());
}
#[test]
fn saved_collections_replace_only_the_target_file() -> Result<(), String> {
    let dir = std::env::temp_dir().join(format!("prisme-collection-{}", std::process::id()));
    std::fs::create_dir(&dir).map_err(|e| e.to_string())?;
    let mut lib = Library::default();
    lib.set(0, "Soir", Look::default())?;
    let exported = lib.slots[0].as_ref().unwrap().export(&dir)?;
    let path = dir.join(exported);
    assert_eq!(Saved::import(&path)?.name, "Soir");
    fs::remove_file(path).unwrap();
    lib.write(&dir)?;
    lib.set(
        0,
        "Jour",
        Look {
            scene: Scene::Solid,
            ..Look::default()
        },
    )?;
    lib.write(&dir)?;
    let read = Library::read(&dir)?;
    assert_eq!(read.slots[0].as_ref().unwrap().name, "Jour");
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
    std::fs::remove_file(dir.join(FILE)).unwrap();
    std::fs::remove_dir(dir).unwrap();
    Ok(())
}

#[cfg(test)]
#[test]
fn routing_is_per_device_and_validated_on_scene_load() {
    let scene: Look = serde_json::from_str(
        r#"{"sampling":{"quality":"Fine","routes":{"keyboard":{"display":1,"delay_ms":80},"govee":{"delay_ms":200}}}}"#,
    ).unwrap();
    assert!(scene.valid());
    let saved = serde_json::to_value(&scene).unwrap();
    assert_eq!(saved["sampling"]["routes"]["keyboard"]["display"], 1);
    assert!(
        serde_json::to_value(Look::default())
            .unwrap()
            .get("sampling")
            .is_none()
    );
    for invalid in [
        r#"{"routes":{"unknown":{"display":1}}}"#,
        r#"{"routes":{"gpu":{"delay_ms":501}}}"#,
        r#"{"routes":{"ram89":{"display":16}}}"#,
        r#"{"routes":{"gpu":{"display":1},"pad":{"display":2},"base":{"display":3},"keyboard":{"display":4}}}"#,
        r#"{"routes":{"pad":{"device_permission":true}}}"#,
    ] {
        let raw = format!(r#"{{"sampling":{invalid}}}"#);
        assert!(!serde_json::from_str::<Look>(&raw).is_ok_and(|l| l.valid()));
    }
}
