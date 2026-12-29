use super::*;
use std::path::PathBuf;

struct Temp(PathBuf);
impl Temp {
    fn new() -> Self {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static SEQUENCE: AtomicUsize = AtomicUsize::new(0);
        let id = SEQUENCE.fetch_add(1, Ordering::Relaxed);
        let n = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path =
            std::env::temp_dir().join(format!("prisme-snapshot-{}-{n}-{id}", std::process::id()));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

#[test]
fn capture_only_has_selected_data_and_does_not_mutate_the_source() {
    let dir = &Temp::new().0;
    assert!(create(dir).is_err());
    fs::write(dir.join("langue.txt"), "fr").unwrap();
    fs::write(dir.join("favoris.json"), "[0,2]").unwrap();
    fs::write(dir.join("plans.json"), r#"{"version":1,"plans":[]}"#).unwrap();
    fs::write(
        dir.join("collections.json"),
        r#"{"version":1,"slots":[{"name":"Jour","look":{}},null,null]}"#,
    )
    .unwrap();
    let macros =
        r#"[{"rules":[{"trigger":"Idle","value":"10","action":{"Level":10},"enabled":true}]}]"#;
    fs::write(dir.join("macros.json"), macros).unwrap();
    for name in ["profile.json", "other.json", "openrgb.dpapi", "secret.txt"] {
        fs::write(dir.join(name), "must stay private").unwrap();
    }
    let first = create(dir).unwrap();
    assert_eq!(first.files, 5);
    assert_eq!(first.slot, 1);
    assert!(!json!(first).to_string().contains("Jour"));
    let data = fs::read(dir.join("snapshot-01.dpapi")).unwrap();
    assert!(!data.windows(4).any(|v| v == b"Jour"));
    let decoded = String::from_utf8(crate::cooling::dpapi(&data, false).unwrap()).unwrap();
    assert!(decoded.contains("Jour"));
    assert!(!decoded.contains("must stay private"));
    assert!(!decoded.contains(r#"enabled\":true"#));
    assert_eq!(fs::read_to_string(dir.join("macros.json")).unwrap(), macros);
    assert_eq!(create(dir).unwrap().slot, 2);
    assert_eq!(fs::read(dir.join("snapshot-01.dpapi")).unwrap(), data);
}

#[test]
fn invalid_or_incompatible_data_does_not_publish_a_partial_snapshot() {
    let dir = &Temp::new().0;
    fs::write(dir.join("langue.txt"), "ja").unwrap();
    for (name, raw) in [
        (
            "collections.json",
            r#"{"version":2,"slots":[null,null,null]}"#,
        ),
        (
            "collections.json",
            r#"{"version":1,"slots":[],"token":"secret"}"#,
        ),
        ("plans.json", r#"{"version":0,"plans":[]}"#),
        ("favoris.json", "[99999999]"),
        ("signalrgb.json", r#"{"version":1,"account":"unsafe"}"#),
        (
            "macros.json",
            r#"[{"rules":[{"trigger":"Idle","value":"5","action":{"Media":1},"enabled":true}]}]"#,
        ),
        (
            "macros.json",
            r#"[{"rules":[{"trigger":"Idle","value":"5","action":{"Saved":0},"enabled":true}]}]"#,
        ),
    ] {
        fs::write(dir.join(name), raw).unwrap();
        assert!(create(dir).is_err(), "{name}");
        assert!(absent(&dir.join("snapshot-01.dpapi")));
        fs::remove_file(dir.join(name)).unwrap();
    }
}

#[test]
fn sessions_reject_exclusive_writes_during_preview_and_while_restore_is_pending() {
    let dir = &Temp::new().0;
    let first = claim(dir, false, false).unwrap();
    let second = claim(dir, false, false).unwrap();
    assert!(claim(dir, true, false).is_err());
    assert!(fs::rename(dir.join(LOCK), dir.join("moved")).is_err());
    drop((first, second));
    let restore = claim(dir, true, false).unwrap();
    assert!(claim(dir, false, false).is_err());
    assert!(claim(dir, true, true).is_err());
    drop(restore);
    fs::write(dir.join(JOURNAL), b"partial").unwrap();
    assert_eq!(claim(dir, false, false).unwrap_err(), PENDING);
    assert_eq!(claim(dir, true, false).unwrap_err(), PENDING);
    assert!(claim(dir, true, true).is_ok());
}

#[test]
fn vault_rejects_corruption_replayed_permissions_and_duplicate_file_targets() {
    let dir = &Temp::new().0;
    fs::write(dir.join("langue.txt"), "en").unwrap();
    create(dir).unwrap();
    let snapshot = path(dir, 1).unwrap();
    let mut sealed = fs::read(&snapshot).unwrap();
    let plain = crate::cooling::dpapi(&sealed, false).unwrap();
    let mut envelope: Value = serde_json::from_slice(&plain).unwrap();
    let last = sealed.len() - 1;
    sealed[last] ^= 1;
    fs::write(&snapshot, sealed).unwrap();
    assert!(read(dir, 1).is_err());
    let original = envelope.clone();
    envelope["version"] = 2.into();
    assert!(Archive::decode(&serde_json::to_vec(&envelope).unwrap()).is_err());
    let entry = original["entries"][0].clone();
    for invalid in [
        json!([entry, entry]),
        json!([{"target":"../other.json","data":"en"}]),
        json!([{"target":{"Named":0},"data":"{}"}]),
        json!([{"target":"Language","data":"EN"}]),
        json!([{"target":"Macros","data":r#"[{"rules":[{"trigger":"Idle","value":"10","action":{"Level":10},"enabled":true}]}]"#}]),
    ] {
        let mut raw = original.clone();
        raw["entries"] = invalid;
        assert!(Archive::decode(&serde_json::to_vec(&raw).unwrap()).is_err());
    }
}

#[test]
fn imported_profiles_exclude_permission_history_and_retain_lighting() {
    let dir = &Temp::new().0;
    let data = json!({
        "version":1,
        "profile":{"fps":32,"display":1,"brightness":45,"smoothing":20,"blur":5,"zones":{},"warnings":[]},
        "archive":{
            "effects":[{"kind":"Screen","selected":true,"color":null,"favorite":true,"previous":false,
                "corrections":[null,null,null,10],"settings":{"audio_reactive":true,"picture_mode":"HD"}}],
            "settings":{"Macroblocks":{"KeyboardHookAllowed":true},"app":{"AdminLaunch":true},"window":{"SilentStart":true},"video":{"display":1}},
            "layout_named":false,"devices":[{"settings":{"conflictBypass":true},"channels":{}}],
            "endpoints":[],"device_views":[],"layout_views":[],"curves":[],"fans":[],"skipped":{}
        }
    });
    let write = |file: &str, value: &Value| {
        fs::write(dir.join(file), serde_json::to_vec(value).unwrap()).unwrap();
    };
    write("signalrgb.json", &data);
    write(
        "signalrgb-copy-02.json",
        &json!({"name":"A","snapshot":data}),
    );
    assert_eq!(create(dir).unwrap().files, 2);
    let archive = read(dir, 1).unwrap();
    for e in archive.entries {
        assert!(e.data.contains("picture_mode"));
        for name in [
            "KeyboardHookAllowed",
            "AdminLaunch",
            "SilentStart",
            "audio_reactive",
            "conflictBypass",
        ] {
            assert!(!e.data.contains(name));
        }
    }
    write(
        "signalrgb-copy-03.json",
        &json!({"name":"a","snapshot":data}),
    );
    assert!(create(dir).is_err());
    assert!(absent(&path(dir, 2).unwrap()));
}

#[test]
fn a_review_changes_when_its_file_baseline_changes_and_does_not_print_data() {
    let dir = &Temp::new().0;
    let path = dir.join("langue.txt");
    fs::write(&path, "en").unwrap();
    create(dir).unwrap();
    assert_eq!(
        dispatch(dir, "--list-snapshots", &[]).unwrap()["snapshots"][0]["slot"],
        1
    );
    let inspect = || dispatch(dir, "--inspect-snapshot", &["1".into()]).unwrap();
    assert_eq!(inspect()["changes"], 0);
    fs::write(&path, "fr").unwrap();
    let a = inspect();
    assert_eq!(a["changes"], 1);
    assert!(a["code"].as_str().is_some_and(|v| v.len() == 16));
    assert!(!a.to_string().contains("\"fr\""));
    fs::write(&path, "ja").unwrap();
    assert_ne!(inspect()["code"], a["code"]);
    assert_eq!(fs::read(&path).unwrap(), b"ja");
}

fn setup_restore(dir: &Path) -> String {
    fs::write(dir.join("langue.txt"), "fr").unwrap();
    fs::write(dir.join("favoris.json"), "[4]").unwrap();
    fs::write(dir.join("favoris-signalrgb.json"), "[1]").unwrap();
    create(dir).unwrap();
    fs::write(dir.join("langue.txt"), "en").unwrap();
    fs::write(dir.join("favoris.json"), "[1,2]").unwrap();
    fs::remove_file(dir.join("favoris-signalrgb.json")).unwrap();
    fs::write(
        dir.join("macros.json"),
        r#"[{"rules":[{"trigger":"Clock","value":"22:12","action":"Next","enabled":true}]}]"#,
    )
    .unwrap();
    fs::write(dir.join("unrelated.txt"), "untouched").unwrap();
    inspect(dir, 1).unwrap().code
}

fn apply(dir: &Path, code: &str) -> Result<Value, String> {
    dispatch(
        dir,
        "--restore-snapshot",
        &["1".into(), "--confirm".into(), code.into()],
    )
}

#[test]
fn restore_requires_current_confirmation_and_preserves_a_version_before_replacing_files() {
    let dir = &Temp::new().0;
    let code = setup_restore(dir);
    assert!(dispatch(dir, "--restore-snapshot", &["1".into()]).is_err());
    assert!(apply(dir, "not authorized").is_err());
    fs::write(dir.join("langue.txt"), "de").unwrap();
    assert!(apply(dir, &code).is_err());
    assert_eq!(fs::read(dir.join("langue.txt")).unwrap(), b"de");
    assert!(absent(&path(dir, 2).unwrap()));
    let result = apply(dir, &inspect(dir, 1).unwrap().code).unwrap();
    assert_eq!(result["previous"], 2);
    assert_eq!(result["restored"], 4);
    assert_eq!(fs::read(dir.join("langue.txt")).unwrap(), b"fr");
    assert_eq!(fs::read(dir.join("favoris.json")).unwrap(), b"[4]");
    assert_eq!(
        fs::read(dir.join("favoris-signalrgb.json")).unwrap(),
        b"[1]"
    );
    assert!(
        fs::read_to_string(dir.join("macros.json"))
            .unwrap()
            .contains(r#""enabled":false"#)
    );
    assert_eq!(read(dir, 2).unwrap().get(Target::Language), Some("de"));
    assert_eq!(fs::read(dir.join("unrelated.txt")).unwrap(), b"untouched");
    assert!(ready(dir).is_ok());
    let no_change = apply(dir, &inspect(dir, 1).unwrap().code).unwrap();
    assert_eq!(no_change["restored"], 0);
    assert!(absent(&path(dir, 3).unwrap()));
}

#[test]
fn an_open_target_rolls_back_the_already_applied_files_and_keeps_the_original_macro() {
    let dir = &Temp::new().0;
    let code = setup_restore(dir);
    let held = fs::OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ)
        .open(dir.join("favoris.json"))
        .unwrap();
    assert!(apply(dir, &code).is_err());
    drop(held);
    assert!(ready(dir).is_ok());
    assert_eq!(fs::read(dir.join("langue.txt")).unwrap(), b"en");
    assert_eq!(fs::read(dir.join("favoris.json")).unwrap(), b"[1,2]");
    assert!(absent(&dir.join("favoris-signalrgb.json")));
    assert!(
        fs::read_to_string(dir.join("macros.json"))
            .unwrap()
            .contains(r#""enabled":true"#)
    );
    assert_eq!(read(dir, 2).unwrap().get(Target::Language), Some("en"));
}

#[test]
fn a_stale_staging_file_or_an_unexpected_confirmation_never_replaces_user_data() {
    let dir = &Temp::new().0;
    let code = setup_restore(dir);
    let witness = dir.join(".restore-langue.txt.previous");
    fs::write(&witness, "foreign").unwrap();
    assert!(apply(dir, &code).is_err());
    assert_eq!(fs::read(&witness).unwrap(), b"foreign");
    assert_eq!(fs::read(dir.join("langue.txt")).unwrap(), b"en");
    for tail in [
        vec!["-1", "--confirm", &code],
        vec!["1", "--confirm", ""],
        vec!["1", "--yes", &code],
        vec!["1", "--confirm", &code, "other"],
    ] {
        let values = tail.into_iter().map(String::from).collect::<Vec<_>>();
        assert!(dispatch(dir, "--restore-snapshot", &values).is_err());
    }
    assert!(absent(&path(dir, 2).unwrap()));
}

#[test]
fn changed_content_during_recovery_stays_intact_and_does_not_unlock_the_studio() {
    let dir = &Temp::new().0;
    fs::write(dir.join(JOURNAL), b"invalid").unwrap();
    assert!(dispatch(dir, "--recover-snapshot", &["--confirm".into()]).is_err());
    assert!(claim(dir, false, false).is_err());
    assert_eq!(fs::read(dir.join(JOURNAL)).unwrap(), b"invalid");
}

const CHILD_DIR: &str = "PRISME_UNIT_SNAPSHOT_DIRECTORY";

#[test]
#[ignore = "Only invoked by the interrupted restore fixture"]
fn interrupted_restore_child() {
    let name = std::env::var(CHILD_DIR).unwrap();
    let suffix = name.strip_prefix("prisme-snapshot-").unwrap();
    assert!(suffix.split('-').count() == 3 && suffix.split('-').all(|s| s.parse::<u128>().is_ok()));
    let dir = std::env::temp_dir().join(name);
    let mode = local_file::read(&dir.join("fixture.txt"), ".txt", 1).unwrap();
    assert!(matches!(mode.as_slice(), b"0" | b"1" | b"2" | b"3" | b"4"));
    let _guard = claim(&dir, true, false).unwrap();
    let plan = Plan::read(&dir, 1).unwrap();
    let mut prepared = plan.prepare(&dir).unwrap();
    if mode != b"2" {
        prepared.stage(&plan).unwrap();
    }
    if mode == b"0" || mode == b"1" || mode == b"4" {
        prepared.install(&dir).unwrap();
    }
    if mode == b"1" {
        prepared.commit(&dir).unwrap();
    }
    fs::write(dir.join("ready.txt"), "ok").unwrap();
    std::thread::sleep(std::time::Duration::from_secs(20));
}

#[test]
fn forced_stop_before_or_after_commit_recovers_the_correct_version() {
    use std::{
        os::windows::process::CommandExt,
        process::Command,
        time::{Duration, Instant},
    };
    for phase in ["0", "1", "2", "3", "4"] {
        let committed = phase == "1";
        let temp = Temp::new();
        let dir = &temp.0;
        setup_restore(dir);
        fs::write(dir.join("fixture.txt"), phase).unwrap();
        let mut child = Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "backup::snapshots::tests::interrupted_restore_child",
                "--ignored",
                "--nocapture",
            ])
            .env(CHILD_DIR, dir.file_name().unwrap())
            .creation_flags(0x08000000) // CREATE_NO_WINDOW
            .spawn()
            .unwrap();
        let deadline = Instant::now() + Duration::from_secs(10);
        while Instant::now() < deadline && absent(&dir.join("ready.txt")) {
            if child.try_wait().ok().flatten().is_some() {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        let busy = claim(dir, true, true).is_err();
        let killed = child.kill();
        let status = child.wait().unwrap();
        assert!(killed.is_ok() && !status.success() && busy && dir.join("ready.txt").is_file());
        assert_eq!(claim(dir, false, false).unwrap_err(), PENDING);
        assert_eq!(
            fs::read(dir.join("langue.txt")).unwrap(),
            if matches!(phase, "2" | "3") {
                b"en"
            } else {
                b"fr"
            }
        );
        let guard = claim(dir, true, true).unwrap();
        assert!(dispatch(dir, "--recover-snapshot", &[]).is_err());
        if matches!(phase, "2" | "3" | "4") {
            let file = dir.join("favoris-signalrgb.json");
            if phase == "4" {
                fs::rename(&file, dir.join("installed")).unwrap();
            }
            fs::write(&file, b"[1]").unwrap();
            for _ in 0..2 {
                assert!(transaction::recover(dir).is_err());
                assert_eq!(fs::read(&file).unwrap(), b"[1]");
                assert_eq!(fs::read(dir.join("langue.txt")).unwrap(), b"en");
            }
            fs::rename(&file, dir.join("protected")).unwrap();
            if phase == "4" {
                fs::rename(dir.join("installed"), &file).unwrap();
            }
        }
        let result = dispatch(dir, "--recover-snapshot", &["--confirm".into()]).unwrap();
        assert_eq!(result["committed"], committed);
        assert_eq!(
            fs::read(dir.join("langue.txt")).unwrap(),
            if committed { b"fr" } else { b"en" }
        );
        assert_eq!(dir.join("favoris-signalrgb.json").is_file(), committed);
        if matches!(phase, "2" | "3" | "4") {
            assert_eq!(fs::read(dir.join("protected")).unwrap(), b"[1]");
        }
        assert_eq!(
            fs::read_to_string(dir.join("macros.json"))
                .unwrap()
                .contains(r#""enabled":false"#),
            committed
        );
        drop(guard);
        assert!(claim(dir, false, false).is_ok());
    }
}

fn staged_restore(dir: &Path) -> transaction::Prepared {
    setup_restore(dir);
    let plan = Plan::read(dir, 1).unwrap();
    let mut prepared = plan.prepare(dir).unwrap();
    prepared.stage(&plan).unwrap();
    prepared
}

#[test]
fn interrupted_restore_refuses_to_remove_an_externally_changed_file() {
    let dir = &Temp::new().0;
    let prepared = staged_restore(dir);
    prepared.install(dir).unwrap();
    let path = dir.join("langue.txt");
    fs::write(&path, "de").unwrap();
    assert!(transaction::recover(dir).is_err());
    assert_eq!(fs::read(&path).unwrap(), b"de");
    assert_eq!(
        fs::read(dir.join(".restore-langue.txt.previous")).unwrap(),
        b"en"
    );
    assert!(claim(dir, false, false).is_err());
    fs::write(&path, "fr").unwrap();
    transaction::recover(dir).unwrap();
    assert_eq!(fs::read(path).unwrap(), b"en");
    assert!(ready(dir).is_ok());
}

#[test]
fn identical_foreign_addition_before_staging_or_installation_survives_recovery() {
    for moment in 0..3 {
        let dir = &Temp::new().0;
        setup_restore(dir);
        let plan = Plan::read(dir, 1).unwrap();
        let mut prepared = plan.prepare(dir).unwrap();
        let marker = prepared.marker;
        let foreign = dir.join("favoris-signalrgb.json");
        if moment < 2 {
            fs::write(&foreign, b"[1]").unwrap();
        }
        if moment > 0 {
            prepared.stage(&plan).unwrap();
            if moment == 2 {
                fs::write(&foreign, b"[1]").unwrap();
            }
            assert!(prepared.install(dir).is_err());
        }
        let rollback = transaction::finish(dir, Some(marker));
        assert!(foreign.is_file(), "foreign file removed at phase {moment}");
        assert!(rollback.is_err());
        assert_eq!(fs::read(&foreign).unwrap(), b"[1]");
        assert!(transaction::recover(dir).is_err());
        assert_eq!(fs::read(&foreign).unwrap(), b"[1]");
        fs::rename(&foreign, dir.join("protected")).unwrap();
        transaction::recover(dir).unwrap();
        assert_eq!(fs::read(dir.join("protected")).unwrap(), b"[1]");
        assert_eq!(fs::read(dir.join("langue.txt")).unwrap(), b"en");
    }
}

#[test]
fn identical_foreign_replacement_never_passes_for_a_transaction_file() {
    for file in [
        "favoris-signalrgb.json",
        "langue.txt",
        ".restore-langue.txt.previous",
        ".restore-langue.txt.next",
        JOURNAL,
    ] {
        let dir = &Temp::new().0;
        let prepared = staged_restore(dir);
        if !file.ends_with(".next") {
            prepared.install(dir).unwrap();
        }
        let path = dir.join(file);
        let keep = dir.join("original");
        fs::rename(&path, &keep).unwrap();
        let bytes = fs::read(&keep).unwrap();
        fs::write(&path, &bytes).unwrap();
        for _ in 0..2 {
            let result = transaction::recover(dir);
            assert!(path.is_file(), "deleted foreign {file}");
            assert_eq!(fs::read(&path).unwrap(), bytes, "replaced foreign {file}");
            assert!(result.is_err());
        }
        fs::rename(&path, dir.join("protected")).unwrap();
        fs::rename(&keep, &path).unwrap();
        transaction::recover(dir).unwrap();
        assert_eq!(fs::read(dir.join("protected")).unwrap(), bytes);
        assert!(ready(dir).is_ok());
    }
}

#[test]
fn commit_cleanup_rejects_a_replacement_original_and_preserves_its_bytes() {
    let dir = &Temp::new().0;
    let prepared = staged_restore(dir);
    prepared.install(dir).unwrap();
    prepared.commit(dir).unwrap();
    let previous = dir.join(".restore-langue.txt.previous");
    fs::rename(&previous, dir.join("held")).unwrap();
    fs::write(&previous, b"en").unwrap();
    assert!(transaction::recover(dir).is_err());
    assert_eq!(fs::read(&previous).unwrap(), b"en");
    fs::rename(&previous, dir.join("protected")).unwrap();
    fs::rename(dir.join("held"), &previous).unwrap();
    assert_eq!(transaction::recover(dir).unwrap()["committed"], true);
    assert_eq!(fs::read(dir.join("protected")).unwrap(), b"en");
    assert_eq!(fs::read(dir.join("langue.txt")).unwrap(), b"fr");
}

#[test]
fn recovery_refuses_a_second_link_to_the_installed_file() {
    let dir = &Temp::new().0;
    let prepared = staged_restore(dir);
    prepared.install(dir).unwrap();
    let path = dir.join("favoris-signalrgb.json");
    let alias = dir.join("alias");
    fs::hard_link(&path, &alias).unwrap();
    assert!(transaction::recover(dir).is_err());
    assert_eq!(fs::read(&path).unwrap(), b"[1]");
    assert_eq!(fs::read(&alias).unwrap(), b"[1]");
    fs::remove_file(&alias).unwrap();
    transaction::recover(dir).unwrap();
    assert!(absent(&path));
}

#[test]
fn installation_requires_the_staged_file_even_when_replacement_bytes_match() {
    let dir = &Temp::new().0;
    let prepared = staged_restore(dir);
    let next = dir.join(".restore-favoris-signalrgb.json.next");
    fs::rename(&next, dir.join("held")).unwrap();
    fs::write(&next, b"[1]").unwrap();
    assert!(prepared.install(dir).is_err());
    assert!(!dir.join("favoris-signalrgb.json").exists());
    assert!(transaction::recover(dir).is_err());
    assert_eq!(fs::read(&next).unwrap(), b"[1]");
    fs::rename(&next, dir.join("protected")).unwrap();
    fs::rename(dir.join("held"), &next).unwrap();
    transaction::recover(dir).unwrap();
    assert_eq!(fs::read(dir.join("protected")).unwrap(), b"[1]");
}

#[test]
fn confirmation_accounts_for_current_files_outside_the_selected_restore() {
    let dir = &Temp::new().0;
    let code = setup_restore(dir);
    fs::write(dir.join("plans.json"), r#"{"version":1,"plans":[]}"#).unwrap();
    assert!(apply(dir, &code).is_err());
    assert!(absent(&path(dir, 2).unwrap()));
}

#[test]
fn publishing_cannot_replace_a_foreign_file_or_expose_an_incomplete_journal() {
    let dir = &Temp::new().0;
    let path = dir.join(JOURNAL);
    fs::write(&path, b"unrelated").unwrap();
    assert!(physical::publish(&path, b"staged").is_err());
    assert_eq!(fs::read(&path).unwrap(), b"unrelated");
    assert_eq!(fs::read_dir(dir).unwrap().count(), 1);
}

#[test]
fn recovery_rejects_a_mismatched_journal_when_rolling_back_internal_errors() {
    let dir = &Temp::new().0;
    setup_restore(dir);
    let plan = Plan::read(dir, 1).unwrap();
    let marker = plan.prepare(dir).unwrap().marker;
    let path = dir.join(JOURNAL);
    let bytes = fs::read(&path).unwrap();
    let plain = crate::cooling::dpapi(&bytes, false).unwrap();
    let other = crate::cooling::dpapi(&plain, true).unwrap();
    assert_ne!(bytes, other);
    fs::write(&path, &other).unwrap();
    assert!(transaction::finish(dir, Some(marker)).is_err());
    assert_eq!(fs::read(&path).unwrap(), other);
}

#[test]
fn retired_snapshot_takes_a_free_slot_on_undo_and_keeps_newer_content() {
    let dir = &Temp::new().0;
    fs::write(dir.join("langue.txt"), "fr").unwrap();
    create(dir).unwrap();
    let first = list(dir).unwrap().pop().unwrap();
    let retired = retire(dir, &first).unwrap();
    assert!(list(dir).unwrap().is_empty());
    assert!(retired.path.starts_with(dir.join("snapshot-trash")));
    assert!(retired.path.is_file());
    fs::write(dir.join("langue.txt"), "de").unwrap();
    assert_eq!(create(dir).unwrap().slot, 1);
    assert_eq!(undo(dir, &retired).unwrap(), 2);
    assert_eq!(read(dir, 1).unwrap().get(Target::Language), Some("de"));
    assert_eq!(read(dir, 2).unwrap().get(Target::Language), Some("fr"));
    assert!(!retired.path.exists());
}

#[test]
fn stale_review_cannot_retire_or_reinstate_a_different_snapshot() {
    let dir = &Temp::new().0;
    fs::write(dir.join("langue.txt"), "en").unwrap();
    create(dir).unwrap();
    let first = list(dir).unwrap().pop().unwrap();
    fs::write(dir.join("langue.txt"), "de").unwrap();
    create(dir).unwrap();
    let second = fs::read(path(dir, 2).unwrap()).unwrap();
    fs::write(path(dir, 1).unwrap(), &second).unwrap();
    assert!(retire(dir, &first).is_err());
    assert_eq!(fs::read(path(dir, 1).unwrap()).unwrap(), second);
    let retired = retire(dir, &list(dir).unwrap().pop().unwrap()).unwrap();
    fs::write(&retired.path, b"invalid").unwrap();
    assert!(undo(dir, &retired).is_err());
    assert_eq!(fs::read(&retired.path).unwrap(), b"invalid");
}

#[test]
fn full_shelf_prevents_restore_and_preserves_retired_copies() {
    let dir = &Temp::new().0;
    let code = setup_restore(dir);
    let bytes = fs::read(path(dir, 1).unwrap()).unwrap();
    for slot in 2..=CAPACITY {
        fs::write(path(dir, slot).unwrap(), &bytes).unwrap();
    }
    assert_eq!(apply(dir, &code).unwrap_err(), FULL);
    assert_eq!(fs::read(dir.join("langue.txt")).unwrap(), b"en");
    let retired = retire(dir, &list(dir).unwrap().remove(0)).unwrap();
    assert_eq!(apply(dir, &code).unwrap()["previous"], 16);
    assert_eq!(undo(dir, &retired).unwrap_err(), FULL);
    assert_eq!(fs::read(&retired.path).unwrap(), bytes);
}

#[test]
fn resealing_the_same_snapshot_invalidates_previous_confirmation() {
    let dir = &Temp::new().0;
    let code = setup_restore(dir);
    let first = path(dir, 1).unwrap();
    let sealed = fs::read(&first).unwrap();
    let plain = crate::cooling::dpapi(&sealed, false).unwrap();
    fs::write(first, crate::cooling::dpapi(&plain, true).unwrap()).unwrap();
    assert!(apply(dir, &code).is_err());
    assert!(absent(&path(dir, 2).unwrap()));
}

#[test]
fn oversized_input_and_directory_collisions_do_not_publish_or_replace_data() {
    let dir = &Temp::new().0;
    let lang = dir.join("langue.txt");
    fs::write(&lang, "en                 ").unwrap();
    assert!(create(dir).is_err());
    fs::write(&lang, "en").unwrap();
    let first = path(dir, 1).unwrap();
    fs::create_dir(&first).unwrap();
    assert_eq!(create(dir).unwrap().slot, 2);
    let slots = list(dir).unwrap();
    assert!(slots[1].created.is_none() && slots[1].slot == 1);
    assert!(retire(dir, &slots[1]).is_err());
    fs::write(dir.join("snapshot-trash"), "foreign").unwrap();
    assert!(retire(dir, &slots[0]).is_err());
    assert_eq!(fs::read(dir.join("snapshot-trash")).unwrap(), b"foreign");
    assert!(first.is_dir());
    assert!(path(dir, 2).unwrap().is_file());
}
