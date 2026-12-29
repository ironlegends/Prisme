//! Tests des appareils à l’écran : géométrie, sélection, placement et peinture.
use super::*;
#[test]
fn hovering_links_only_visible_channels_and_never_changes_the_selection() {
    let mut d = Desk::new();
    d.page = 2;
    d.zone = 5;
    let before = (d.zone, d.mode, d.look.clone());
    assert_eq!(placement::linked_zone(&d, 6406), None);
    assert_eq!(placement::linked_zone(&d, 943), Some(5));
    placement::click(null_mut(), &mut d, 943);
    assert_eq!(placement::linked_zone(&d, 6406), None);
    d.studio.solo = false;
    assert_eq!(placement::linked_zone(&d, 6406), Some(6));
    assert_eq!(placement::linked_zone(&d, 6426), Some(6));
    assert_eq!(placement::linked_zone(&d, 6434), None);
    d.studio.layout_hover = Some(6);
    let sheet = pages::compose(&d, &View::default(), [MIN_W, MIN_H]);
    assert!(sheet.control(6406).unwrap().linked);
    assert!(!sheet.control(6405).unwrap().linked);
    d.studio.hidden |= 1 << 6;
    assert_eq!(placement::linked_zone(&d, 6426), None);
    assert_eq!(before, (d.zone, d.mode, d.look.clone()));
    placement::click(null_mut(), &mut d, 947);
    assert_eq!(placement::linked_zone(&d, 472), Some(9));
    assert_eq!(placement::linked_zone(&d, 6403), None);
}
#[test]
fn layout_expands_device_channels_in_place_and_preserves_the_hardware_state() {
    let mut d = Desk::new();
    d.page = 2;
    let v = View::default();
    let before = (d.mode, d.look.clone());
    for (button, zones) in [(943, 3..9), (944, 9..13), (945, 13..15)] {
        let previous = d.zone;
        fields::click(null_mut(), &mut d, &v, button).unwrap();
        assert_eq!(d.zone, previous);
        for dims in [[MIN_W, MIN_H], [1344, 836], [1920, 1080]] {
            let page = pages::compose(&d, &v, dims);
            let mut controls = Vec::new();
            for id in (940..948)
                .chain(950..958)
                .chain(zones.clone().flat_map(|z| [6400 + z, 6420 + z]))
            {
                let [x, y, w, h] = page.control(id).unwrap_or_else(|| panic!("no {id}")).pos;
                assert!(
                    w >= 28 && h >= 28 && y + h <= page.work[1] + page.work[3],
                    "{id} at {dims:?}"
                );
                assert!(
                    controls
                        .iter()
                        .all(|&(a, b, c, e)| x >= a + c || x + w <= a || y >= b + e || y + h <= b),
                    "{id}"
                );
                controls.push((x, y, w, h));
            }
        }
        let zone = zones.end - 1;
        fields::click(null_mut(), &mut d, &v, 6400 + zone).unwrap();
        assert_eq!(d.zone, zone as usize);
        assert_ne!(placement::visible(&d) & (1 << zone), 0);
        fields::click(null_mut(), &mut d, &v, 6420 + zone).unwrap();
        assert_eq!(placement::visible(&d) & (1 << zone), 0);
        fields::click(null_mut(), &mut d, &v, 6420 + zone).unwrap();
        assert_ne!(placement::visible(&d) & (1 << zone), 0);
        fields::click(null_mut(), &mut d, &v, button).unwrap();
        assert!(
            pages::compose(&d, &v, [MIN_W, MIN_H])
                .control(6400 + zone)
                .is_none()
        );
        assert_eq!((d.mode, d.look.clone()), before);
    }
}
#[test]
fn layout_shows_a_legend_for_every_real_keyboard_light() {
    let titles = legends::current();
    assert_eq!(titles.len(), paint::count("keyboard"));
    for (i, title) in titles.iter().enumerate() {
        assert!(
            !title.trim().is_empty() && !title.contains(char::is_control),
            "key {i}"
        );
    }
    for (i, expected) in [
        (0, "M1"),
        (1, "Esc"),
        (13, "F12"),
        (17, "M2"),
        (39, "M3"),
        (61, "M4"),
        (79, "M5"),
        (98, "M6"),
        (110, "0"),
    ] {
        assert_eq!(titles[i], expected);
    }
    assert_eq!(legends::scan_code(41), Some(0x10));
    assert_eq!(legends::scan_code(63), Some(0x1e));
    assert_eq!(legends::scan_code(81), Some(0x2c));
}
#[test]
fn layout_starts_on_one_named_device_and_visibility_never_affects_the_outputs() {
    let mut d = Desk::new();
    d.page = 2;
    let v = View::default();
    let before = (d.mode, d.look.clone());
    let s = pages::compose(&d, &v, [MIN_W, MIN_H]);
    assert!(!d.studio.grid && d.studio.solo);
    for id in 940..948 {
        let b = s.control(id).expect("one device per row");
        assert!(!b.title.is_empty());
        assert!(s.control(id + 10).is_some());
    }
    assert!(s.control(940).unwrap().title.contains("BlackWidow"));
    assert!(s.control(947).unwrap().title.contains("Govee"));
    for id in [941, 951, 950, 932, 932] {
        fields::click(null_mut(), &mut d, &v, id).unwrap();
        if id == 941 {
            assert_eq!(d.key(), "pad");
        }
        assert_eq!((d.mode, d.look.clone()), before);
    }
}
#[test]
fn dreamview_selection_and_gradient_follow_the_active_layout() {
    let mut d = Desk::new();
    d.zone = 16;
    d.page = 2;
    let mut lamp = crate::govee::tests::binding();
    lamp.device.sku = "H61D2";
    let mut v = View::default();
    v.paired = Some(lamp);
    v.rope_profile = true;
    let source = [[0, 0, 1, 1]; 255];
    v.original_areas = Some(source.into());
    fields::click(null_mut(), &mut d, &v, 428).unwrap();
    group(&mut d, &v, 79).unwrap();
    assert_eq!(d.look.rope(&source)[254], [1, 0, 1, 1]);
    d.segment = 254;
    let plan = pages::compose(&d, &v, [MIN_W, MIN_H]);
    assert_eq!(plan.control(467).unwrap().title, "255");
    assert!(plan.control(468).is_none());
    change(&mut d, &v, 461, 255).unwrap();
    click(null_mut(), &mut d, &v, 455).unwrap();
    assert_eq!(d.look.paint.color("govee", 254), Some(d.studio.second));
    assert!(d.look.valid());

    v.original_areas = Some([[0, 0, 1, 1]; 17].into());
    lan::tick(&mut d, &v);
    assert!(d.segment < 17 && d.studio.point < 17);
    assert!(change(&mut d, &v, 461, 18).is_err());
    let plan = pages::compose(&d, &v, [MIN_W, MIN_H]);
    assert!(plan.control(441).unwrap().title.contains("17"));
    assert_eq!(selected_set(&d).count_ones(), 1);
    let cells = palette_keys([0, 0, 480, 219], "govee", &v);
    assert_eq!(cells.len(), 17);
    assert!(cells.iter().all(|[_, y, _, h]| y + h <= 219 - 38));
    click(null_mut(), &mut d, &v, 455).unwrap();
    assert_eq!(d.look.paint.color("govee", 16), Some(d.studio.second));
    assert_eq!(d.look.paint.color("govee", 17), None);

    v.original_areas = None;
    v.rope_profile = false;
    lan::tick(&mut d, &v);
    assert_eq!((d.segment, d.studio.point), (0, 0));
    d.page = 15;
    let paint = pages::compose(&d, &v, [MIN_W, MIN_H]);
    assert!(!paint.control(455).unwrap().enabled);
    assert!(change(&mut d, &v, 461, 2).is_err());
}
#[test]
fn typed_coordinates_move_a_rope_segment_without_moving_its_neighbour() {
    let mut d = Desk::new();
    d.zone = 16;
    let mut v = View::default();
    let source = [[0, 0, 2, 3]; 10];
    v.original_areas = Some(source.into());
    change(&mut d, &v, 930, 7).unwrap();
    change(&mut d, &v, 931, 4).unwrap();
    let now = d.look.rope(&source);
    assert_eq!(now[0], [7, 4, 2, 3]);
    assert_eq!(now[1..], source[1..]);
}
#[test]
fn cancel_and_remove_are_limited_to_the_canvas() {
    let mut d = Desk::new();
    d.page = 2;
    d.zone = 16;
    let mut v = View::default();
    v.original_areas = Some([[0, 0, 1, 1]; 10].into());
    let initial = (d.mode, d.look.clone());
    d.studio.sources = true;
    fields::click(null_mut(), &mut d, &v, 934).unwrap();
    assert!(!d.studio.sources);
    assert_eq!(selected_set(&d).count_ones(), 0);
    assert_eq!(placement::shown(&d, &v).len(), 10);
    fields::click(null_mut(), &mut d, &v, 466).unwrap();
    assert!(selected_set(&d).contains(3));
    d.studio.layout_hover = Some(3);
    fields::click(null_mut(), &mut d, &v, 935).unwrap();
    let plan = pages::compose(&d, &v, [1344, 836]);
    assert!(!plan.controls.iter().any(|w| w.linked));
    assert!(placement::shown(&d, &v).is_empty());
    assert_eq!((d.mode, d.look.clone()), initial);
}
#[test]
fn hiding_all_stops_keyboard_movement_until_a_new_selection() {
    let mut d = Desk::new();
    d.page = 2;
    d.zone = 16;
    let mut v = View::default();
    v.original_areas = Some([[0, 0, 1, 1]; 10].into());
    let before = d.look.clone();
    placement::click(null_mut(), &mut d, 932);
    assert!(placement::shown(&d, &v).is_empty());
    let _ = group(&mut d, &v, 79);
    assert_eq!(d.look, before);
    placement::click(null_mut(), &mut d, 947);
    assert_eq!(placement::shown(&d, &v).len(), 10);
    group(&mut d, &v, 79).unwrap();
    assert_ne!(d.look, before);
}
#[test]
fn rotation_and_offset_preserve_the_place_where_the_user_grabbed_the_device() {
    let m = Shape {
        center: [100., 80.],
        zone: 4,
        size: [120., 10.],
        angle: 90.,
    };
    let a = [15, 20, 640, 400];
    assert!(!m.has([130., 80.]));
    assert!(m.has([100., 129.]));
    let grab = hit(&[m], 1, [215, 260], a, false).unwrap();
    assert_eq!(grab.shape.zone, 4);
    assert_ne!(grab.kind, MoveKind::Resize);
    assert_eq!(slide(grab, a, [225, 270], false, Some(4)), [105., 85.]);
    assert_eq!(slide(grab, a, [225, 270], true, Some(4)), [104., 84.]);
    assert!(hit(&[m], 1, [215, 260], a, true).is_none());
    assert_eq!(
        hit(&[m], 4, m.corners(a)[0], a, true).unwrap().kind,
        MoveKind::Resize
    );
}
#[test]
fn the_space_bar_and_numpad_cover_their_whole_keys_without_obscuring_neighbours() {
    for (w, h) in [(252, 75), (305, 83), (488, 168), (768, 511)] {
        let points = keys([0, 0, w, h], "keyboard");
        assert!(points[102][2] > points[101][2] * 4);
        assert!(points[60][3] > points[59][3]);
        for (i, &[x, y, a, b]) in points.iter().enumerate() {
            assert!(x >= 0 && y >= 0 && x + a <= w && y + b <= h);
            for &[l, t, p, q] in &points[..i] {
                assert!(l + p <= x || t + q <= y || x + a <= l || y + b <= t, "{i}");
            }
        }
    }
}
#[test]
fn desk_actions_reach_the_selected_device_without_enabling_outputs() {
    let mut d = Desk::new();
    let v = View::default();
    let outputs = d.mode;
    d.studio.output_preview = true;
    for (id, page, name) in [(478, 2, "govee"), (477, 15, "keyboard")] {
        d.page = 0;
        let s = pages::compose(&d, &v, [MIN_W, MIN_H]);
        assert!(s.control(id).unwrap().enabled);
        fields::click(null_mut(), &mut d, &v, id).unwrap();
        assert_eq!(d.page, page);
        assert_eq!(d.key(), name);
        assert_eq!(d.mode, outputs);
    }
}
#[test]
fn physical_click_selects_the_source_point_driving_that_output_when_reversed() {
    for (id, key) in [(ROPE, "govee"), (KEYBOARD, "keyboard")] {
        let mut d = Desk::new();
        let v = View::default();
        d.studio.output_preview = true;
        d.look.paint.set_reversed(key, true);
        let s = pages::compose(&d, &v, [MIN_W, MIN_H]);
        let [_, _, w, h] = s.control(id).unwrap().pos;
        let p = if id == KEYBOARD {
            let [x, y, b, c] = keys(keyboard_area(w, h), key)[0];
            [x + b / 2, y + c / 2]
        } else {
            [20, h - 18]
        };
        assert_eq!(target_index(&v, w, h, id, p), Some(0));
        let prev = SHEET.replace(s.into());
        native::DEVICE_POINT.set(Some(p));
        fields::click(null_mut(), &mut d, &v, id).unwrap();
        native::DEVICE_POINT.set(None);
        SHEET.replace(prev);
        assert_eq!(d.studio.point, paint::count(key) - 1);
        if id == ROPE {
            assert_eq!(d.segment, 9);
        }
    }
}
#[test]
fn alignment_respects_rotated_bounds_and_spacing() {
    let a = Shape {
        zone: 0,
        center: [160., 100.],
        size: [40., 20.],
        angle: 90.,
    };
    let b = Shape {
        zone: 1,
        center: [70., 50.],
        size: [40., 8.],
        angle: 0.,
    };
    assert!((a.extent(0) - 10.).abs() < 0.001);
    assert!((a.extent(1) - 20.).abs() < 0.001);
    assert_eq!(aligned_center(a, b, 0), [170., 50.]);
    assert_eq!(aligned_center(a, b, 1), [160., 50.]);
    assert_eq!(aligned_center(a, b, 5), [70., 116.]);
}
#[test]
fn rope_alignment_and_distribution_only_change_selected_segments() {
    let mut d = Desk::new();
    d.zone = 16;
    d.segment = 1;
    let mut v = View::default();
    let mut a = [[0, 0, 1, 1]; 10];
    a[1] = [10, 8, 1, 1];
    a[2] = [2, 3, 1, 1];
    a[3] = [0, 4, 1, 1];
    a[4] = [1, 1, 1, 1];
    v.original_areas = Some(a.into());
    for i in 1..4 {
        d.studio.group.insert(i);
    }
    arrange(&mut d, &v, 4).unwrap();
    let r = d.look.rope(&a);
    assert_eq!(&r[1..4], &[[10, 8, 1, 1], [2, 8, 1, 1], [0, 8, 1, 1]]);
    arrange(&mut d, &v, 6).unwrap();
    let r = d.look.rope(&a);
    assert_eq!(r[2], [5, 8, 1, 1]);
    assert_eq!(r[4..], a[4..]);
    assert!(d.look.valid());
    d.zone = 1;
    d.studio.group = Default::default();
    d.studio.group.insert(2);
    change(&mut d, &v, 445, 147).unwrap();
    assert_eq!(d.look.calibration["pad"].hue, 147);
    assert_eq!(d.look.calibration["base"].hue, 147);
    assert!(!d.look.calibration.contains_key("keyboard"));
}
#[test]
fn translating_a_group_preserves_spacing_even_at_the_canvas_edge() {
    let mut d = Desk::new();
    d.zone = 16;
    d.segment = 1;
    let mut v = View::default();
    let mut a = [[0, 0, 1, 1]; 10];
    a[1] = [7, 6, 1, 2];
    a[2] = [9, 3, 2, 1];
    v.original_areas = Some(a.into());
    d.studio.group.insert(2);
    apply_delta(&mut d, &v, [320., 200.]).unwrap();
    let moved = d.look.rope(&a);
    assert_eq!(&moved[..3], &[[0, 0, 1, 1], [8, 7, 1, 2], [10, 4, 2, 1]]);
    apply_delta(&mut d, &v, [-320., -200.]).unwrap();
    let moved = d.look.rope(&a);
    assert_eq!(&moved[..3], &[[0, 0, 1, 1], [0, 3, 1, 2], [2, 0, 2, 1]]);
}
#[test]
fn output_links_cover_every_zone_without_mixing_controllers() {
    let links: Vec<_> = (0..7).flat_map(output_keys).copied().collect();
    assert_eq!(links.len(), ZONES.len());
    assert!(ZONES.iter().all(|(k, _)| links.contains(k)));
    assert!(output_keys(7).is_empty());
    let mut v = View::default();
    v.samples
        .insert("govee".into(), (0..10u8).map(|x| [x, 1, 2]).collect());
    v.samples.insert("pad".into(), vec![[10, 2, 3]]);
    let rope = output_samples(&v, output_keys(5));
    for (i, col) in rope.iter().enumerate() {
        assert_eq!(*col, rgb([i as u8, 1, 2]))
    }
    assert_eq!(output_samples(&v, output_keys(1)), [rgb([10, 2, 3]); 10]);
    assert_eq!(output_samples(&v, output_keys(6)), [LINE; 10]);
}
#[test]
fn every_painted_point_can_be_selected_individually() {
    for (name, _) in ZONES {
        let rects = palette_keys([10, 10, 480, 219], name, &View::default());
        assert!(
            rects.iter().all(|[_, y, _, h]| y + h <= 10 + 219 - 38),
            "{name} covered by legend"
        );
        assert_eq!(rects.len(), paint::count(name));
        for (i, &[x, y, w, h]) in rects.iter().enumerate() {
            assert_eq!(
                rects
                    .iter()
                    .position(|r| inside(*r, [x + w / 2, y + h / 2])),
                Some(i),
                "{name} point {i}"
            );
        }
    }
}
