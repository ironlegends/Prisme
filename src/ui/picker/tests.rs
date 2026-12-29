//! Tests des listes et du nuancier.
use super::*;

fn panel(body: Body) -> Panel {
    Panel {
        title: String::new(),
        body,
        dims: [398, 470],
        answer: None,
    }
}

#[test]
fn wheel_accumulates_partial_turns_and_counts_multiple_turns() {
    let mut m = Menu::new(&["item"; 50], None);
    let turn = |m: &mut Menu, delta: i16| m.wheel((delta as u16 as usize) << 16);
    for expected in [0, 0, 0, 3] {
        turn(&mut m, -30);
        assert_eq!(m.top, expected);
    }
    turn(&mut m, -240);
    assert_eq!(m.top, 9);
    turn(&mut m, 120);
    assert_eq!(m.top, 6);
    turn(&mut m, -60);
    m.filter("item");
    turn(&mut m, -60);
    assert_eq!(m.top, 0);
}

#[test]
fn visible_row_keeps_original_index_after_filter_and_scroll() {
    let labels = (0..30)
        .map(|i| format!("{} {i}", if i % 2 == 0 { "Écran" } else { "Lampe" }))
        .collect();
    let mut menu = Menu::from_names(labels, None);
    menu.filter("ecran");
    menu.scroll_rows(3);
    let mut p = panel(Body::List(menu));
    let buttons = p.buttons();
    let (id, name, _) = &buttons[2];
    assert_eq!(name, "Écran 8");
    assert!(!p.choose(SCREEN_FIRST));
    assert!(p.choose(*id));
    assert!(matches!(p.answer, Some(Answer::Item(8))));
}

#[test]
fn invalid_color_requires_a_valid_choice_before_apply() {
    let mut colors = Palette::new([11, 22, 33]);
    colors.typed("#123456");
    colors.typed("#123");
    let mut p = panel(Body::Paint(colors));
    assert!(!p.choose(APPLY));
    assert!(!p.choose(ORIGINAL));
    assert!(p.choose(APPLY));
    assert!(matches!(p.answer, Some(Answer::Color([11, 22, 33]))));
}

#[test]
fn filtered_translations_and_native_language_names_keep_their_indices() {
    i18n::test_language("en");
    let pages = ["Découvrir", "Éclairage", "Paramètres"].map(str::to_string);
    let mut menu = Menu::translated(922, &pages, Some(1));
    menu.filter("sett");
    assert_eq!(menu.get(), Some(2));
    let names: Vec<_> = i18n::LANGUAGES.iter().map(|l| l.1.to_string()).collect();
    let mut menu = Menu::translated(4200, &names, Some(0));
    assert_eq!(menu.names, names);
    for (index, name) in names.iter().enumerate() {
        menu.filter(name);
        assert_eq!(menu.get(), Some(index));
    }
    for (query, code) in [
        ("tieng viet", "vi"),
        ("espanol", "es"),
        ("turkce", "tr"),
        ("portugues (brasil)", "pt-BR"),
        ("portugues (portugal)", "pt-PT"),
    ] {
        menu.filter(query);
        assert_eq!(menu.get().map(|i| i18n::LANGUAGES[i].0), Some(code));
    }
    for id in [541, 544, 590, 811, 4100, 4159, 4320, 4325, 4450] {
        assert_eq!(Menu::translated(id, &pages, None).names, pages);
    }
    let rules = ["Premier plan · Éclairage · Paramètres".to_owned()];
    assert_eq!(
        Menu::translated(564, &rules, None).names,
        ["Foreground app · Éclairage · Paramètres"]
    );
}
#[test]
fn filtering_keeps_identity_after_scrolling_and_an_empty_query() {
    let all: Vec<String> = SCENES.iter().map(|s| s.name().to_string()).collect();
    let mut m = Menu::new(&all, Some(40));
    assert_eq!(m.get(), Some(40));
    assert!(m.top > 0);
    m.filter("aurore boreale");
    assert_eq!(m.get(), Some(1));
    m.move_by(1);
    assert_eq!(m.get(), Some(1));
    m.filter("zzz___");
    m.move_by(-1);
    assert_eq!(m.get(), None);
    m.filter("");
    assert_eq!(m.get(), Some(40));
    m.move_by(5000);
    assert_eq!(m.get(), Some(all.len() - 1));
    assert_eq!(m.top + m.rows, all.len());
    let len = all.len();
    m.scroll_bar(0);
    assert_eq!(m.top, 0);
    assert!(m.focus < m.rows);
    m.scroll_bar(999);
    assert_eq!(m.top + m.rows, len);
    m.scroll_rows(-3);
    assert_eq!(m.top + m.rows, len - 3);
    m.filter("zzz inexistante");
    m.scroll_bar(300);
    m.scroll_rows(3);
    assert_eq!(m.get(), None);
}
#[test]
fn colors_accept_hex_and_decimal_triplets_without_implicit_clamping() {
    for good in ["#f80073", "F80073", "248, 0, 115"] {
        assert_eq!(parse(good), Some([248, 0, 115]));
    }
    for bad in [
        "#ff", "12345", "ABCDEF00", "1,2,3,4", "1,2,256", "-1,0,0", "#FF,0,0", "é299ab",
    ] {
        assert_eq!(parse(bad), None);
    }
    for col in [
        [0u8; 3],
        [255; 3],
        [128; 3],
        [8, 117, 209],
        [255, 55, 0],
        [171, 7, 255],
        [0, 255, 56],
    ] {
        assert_eq!(Hsv::from(col).to_rgb(), col);
    }
}
#[test]
fn plane_includes_white_black_and_primary_colors() {
    let mut p = Palette::new([255, 0, 0]);
    let [x, y, w, h] = PLANE;
    p.drag(1, [x, y]);
    assert_eq!(p.color, [255; 3]);
    p.drag(1, [x + w * 2, y]);
    assert_eq!(p.color, [255, 0, 0]);
    p.drag(2, [HUE[0] + (HUE[2] - 1) / 3, HUE[1]]);
    assert_eq!(p.color, [0, 255, 0]);
    p.drag(1, [x + w * 2, y + h]);
    assert_eq!(p.color, [0; 3]);
    p.typed("zz");
    assert!(!p.valid);
    p.typed("#102030");
    assert!(p.valid);
    assert_eq!(p.color, [16, 32, 48]);
}
