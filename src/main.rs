//! Point d’entrée : options de la ligne de commande, puis fenêtre ou réponse JSON.
#![windows_subsystem = "windows"]
mod art;
mod atelier;
mod audio;
mod backup;
mod balance;
mod capture;
mod cooling;
mod desktop;
mod effects;
mod engine;
mod evga;
mod face;
mod games;
mod geometry;
mod govee;
mod grade;
mod hardware;
mod hd;
mod history;
mod hud;
mod i18n;
mod lan;
mod local_api;
mod local_file;
#[cfg(any(
    test,
    feature = "mobile-studio-transport",
    feature = "mobile-trust-experimental"
))]
mod mobile_origin;
#[cfg(any(test, feature = "mobile-studio-transport"))]
mod mobile_pairing;
#[cfg(feature = "mobile-studio-transport")]
mod mobile_studio;
#[cfg(feature = "mobile-studio-remote")]
mod mobile_telemetry;
#[cfg(any(
    all(test, feature = "mobile-trust-lab"),
    feature = "mobile-trust-experimental"
))]
mod mobile_trust;
mod monitor;
mod motion;
mod openrgb;
mod openrgb_portable;
mod paint;
mod processes;
mod profile;
mod rules;
mod runtime;
mod scapes;
mod signal_import;
mod studio;
mod timeline;
mod ui;
mod usb;
mod vengeance;

fn cli(args: &[String]) -> Result<serde_json::Value, String> {
    use serde_json::json;
    use std::path::Path;
    let Some((flag, tail)) = args.split_first() else {
        return Err("Use --help to list commands.".into());
    };
    // Preserve scripts written for 0.5, including read-only measurement tools.
    let op = match flag.as_str() {
        "--inspecter-signalrgb" => "--inspect-signalrgb",
        "--importer-signalrgb" => "--import-signalrgb",
        "--profil-signalrgb-actif" => "--use-live-signalrgb",
        "--sauvegarde" => "--export-profile",
        "--verifier-profil" => "--verify-profile",
        "--mesure" => "--measure",
        "--synthese" => "--synthetic",
        other => other,
    };
    match (op, tail) {
        ("--help", []) => Ok(json!({"commands":[
            "--help","--version","--list-effects","--check-effect PATH",
            "--check-pack PATH","--export-pack PATH NUMBER NEW_PATH",
            "--inspect-signalrgb","--import-signalrgb","--use-live-signalrgb",
            "--inspect-fan-profiles","--import-fan-profiles","--check-gpu-cooling","--export-profile","--verify-profile",
            "--inspect-file-sensor PATH","--check-fan-adapter","--check-fan-adapter --case-only","--replay-cooling",
            "--check-cooling","--check-cooling --lhm","--cooling-catalog",
            "--list-snapshots","--create-snapshot","--inspect-snapshot SLOT",
            "--restore-snapshot SLOT --confirm CODE","--recover-snapshot --confirm",
            "--measure SECONDS","--synthetic SECONDS","--diagnostic","--openrgb","--openrgb --capabilities","--api COMMAND","--mcp"
        ]})),
        ("--version", []) => Ok(json!({"version":env!("CARGO_PKG_VERSION")})),
        ("--list-effects", []) => Ok(local_api::catalogue()),
        #[cfg(any(test, feature = "studio-lab"))]
        ("--fixture", []) => runtime::fixture(),
        ("--check-pack", [path]) => studio::packs::check(Path::new(path)),
        ("--export-pack", [path, number, dest]) => {
            studio::packs::extract(Path::new(path), number, Path::new(dest))
        }
        ("--check-effect", [path]) => {
            let layers = effects::import(Path::new(path))
                .map_err(|_| "Invalid effect or inaccessible local file.")?;
            let links = layers.iter().map(|l| l.links.len()).sum::<usize>();
            Ok(json!({"layers":layers.len(),"links":links}))
        }
        ("--api", rest) => local_api::cli(rest),
        ("--openrgb", [flag]) if flag == "--capabilities" => {
            Ok(json!({"sdk": 6, "controllers": openrgb::probe()?.controllers}))
        }
        ("--openrgb", []) => {
            let inventory = openrgb::probe()?;
            Ok(serde_json::json!({
                "server": "127.0.0.1:6742",
                "sdk": 6,
                "targets": inventory.targets,
                "points": inventory.points,
                "other_count": inventory.other_count,
                "direct_candidates": inventory.direct.len(),
            }))
        }
        (
            "--list-snapshots" | "--create-snapshot" | "--inspect-snapshot" | "--restore-snapshot"
            | "--recover-snapshot",
            _,
        ) => backup::snapshots::cli(op, tail),
        ("--inspect-signalrgb" | "--import-signalrgb", []) => {
            let snapshot = signal_import::read_current()?;
            let report = snapshot.report();
            let imported = op == "--import-signalrgb";
            if imported {
                let _guard = backup::snapshots::mutation()?;
                snapshot.persist()?;
            }
            Ok(json!({"imported":imported,"report":report}))
        }
        ("--inspect-fan-profiles" | "--import-fan-profiles", []) => {
            cooling::report(op == "--import-fan-profiles")
        }
        ("--inspect-file-sensor", [path]) => Ok(json!({
            "mode": "preview", "temperature_c": cooling::readings::file_sensor(Path::new(path))
        })),
        ("--use-live-signalrgb", []) => {
            let _guard = backup::snapshots::mutation()?;
            signal_import::forget()?;
            Ok(json!({"source":"SignalRGB"}))
        }
        ("--diagnostic", []) => runtime::diagnostic(),
        ("--cooling-catalog", []) => Ok(cooling::compatibility::catalog()),
        ("--check-cooling", []) => Ok(cooling::compatibility::local()),
        ("--check-cooling", [flag]) if flag == "--lhm" => {
            cooling::compatibility::snapshot(std::io::stdin().lock())
        }
        ("--check-gpu-cooling", []) => Ok(monitor::gpu::check()),
        ("--replay-cooling", []) => cooling::replay::run(std::io::stdin().lock()),
        ("--check-fan-adapter", []) => Ok(cooling::adapter::check(false)),
        ("--check-fan-adapter", [flag]) if flag == "--case-only" => {
            Ok(cooling::adapter::check(true))
        }
        ("--export-profile", []) => backup::Backup::export(),
        ("--verify-profile", []) => {
            let b = backup::Backup::read()?;
            let zones = b.profile.zones.len();
            let samples = engine::Layout::new(&b.profile).count();
            let segments = b.govee.as_ref().map_or(0, |g| g.areas.len());
            Ok(json!({"zones":zones,"samples":samples,"segments":segments}))
        }
        ("--measure" | "--synthetic", [len]) => {
            let seconds = len
                .parse::<u64>()
                .ok()
                .filter(|s| (1..=600).contains(s))
                .ok_or("Duration must be between 1 and 600 seconds.")?;
            runtime::measure(seconds, op == "--synthetic")
        }
        _ => Err("Use --help to list commands.".into()),
    }
}
fn write_json(mut dst: impl std::io::Write, value: &serde_json::Value) -> std::io::Result<()> {
    writeln!(dst, "{value}")
}
fn main() -> std::process::ExitCode {
    use std::process::ExitCode;
    use windows_sys::Win32::UI::HiDpi::*;
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    if let Some(code) = vengeance::dispatch(&args) {
        return code;
    }
    #[cfg(all(prisme_cooling, not(prisme_cooling_trial)))]
    if let [command] = args.as_slice()
        && let Some(code) = cooling::replay::direct::run::owner::dispatch(command)
    {
        return code;
    }
    #[cfg(prisme_cooling_trial)]
    if args == ["--cooling-qualification"] {
        return cooling::replay::direct::run::qualify();
    }
    #[cfg(all(feature = "gpu-sensor", not(feature = "studio-lab")))]
    if let Some(code) = monitor::gpu::sensor::dispatch(&args) {
        return code;
    }
    if args == ["--mcp"] {
        return local_api::mcp_stdio();
    }
    // SAFETY: avant toute création de fenêtre ou lecture de dimensions.
    unsafe {
        if SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) == 0 {
            SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_SYSTEM_AWARE);
        }
    }
    let _session = desktop::DisplaySession::new();
    let show = args.is_empty();
    #[cfg(feature = "mobile-trust-rgb-owner")]
    let show = ui::installed_iphone(&args) || show;
    #[cfg(feature = "mobile-studio-transport")]
    let show = show || (_session.is_some() && ui::configure_mobile(&args));
    #[cfg(feature = "mobile-trust-experimental")]
    let show = show
        || match ui::configure_trust(&args) {
            Ok(requested) => requested,
            Err(reason) => {
                ui::error(reason);
                return ExitCode::FAILURE;
            }
        };
    if show {
        if let Err(e) = backup::snapshots::session().and_then(|_guard| ui::show()) {
            ui::error(&e);
            return ExitCode::FAILURE;
        }
        ExitCode::SUCCESS
    } else {
        let (value, code) = match cli(&args) {
            Ok(v) => (v, ExitCode::SUCCESS),
            Err(e) => (
                serde_json::json!({"error":i18n::text(e)}),
                ExitCode::FAILURE,
            ),
        };
        if write_json(std::io::stdout().lock(), &value).is_err() {
            return ExitCode::FAILURE;
        }
        code
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cooling_probe_is_read_only_and_never_opens_hardware_in_tests() {
        let check = |args: &[&str]| cli(&args.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        assert!(check(&["--check-gpu-cooling", "--apply"]).is_err());
        assert!(check(&["--check-cooling", "--apply"]).is_err());
        let isolated = check(&["--check-cooling"]).unwrap();
        assert_eq!(isolated["source"], "isolated");
        assert_eq!(isolated["detected"], serde_json::json!([]));
        assert_eq!(isolated["write_access"], "refused");
        assert!(check(&["--calibrate-gpu", "0"]).is_err());
        assert!(check(&["--check-fan-adapter", "--apply"]).is_err());
        assert!(check(&["--replay-cooling", "--apply"]).is_err());
        let passive = check(&["--check-fan-adapter"]).unwrap();
        assert_eq!(
            check(&["--check-fan-adapter", "--case-only"]).unwrap(),
            passive
        );
        assert!(check(&["--check-fan-adapter", "--case-only", "--apply"]).is_err());
        assert_eq!(passive["mode"], "read-only");
        assert_eq!(passive["write_access"], "refused");
        assert_eq!(passive["hardware_queries"], "isolated");
        assert_eq!(passive["gpu"]["main_rpm"], serde_json::Value::Null);
        assert_eq!(
            check(&["--check-gpu-cooling"]).unwrap(),
            serde_json::json!({"mode":"read-only","hardware":"isolated","writes":false})
        );
    }

    #[test]
    fn offline_help_catalogue_and_examples_do_not_require_a_running_api() {
        assert_eq!(
            cli(&["--version".into()]).unwrap()["version"],
            env!("CARGO_PKG_VERSION")
        );
        let help = cli(&["--help".into()]).unwrap();
        assert!(
            help["commands"]
                .as_array()
                .unwrap()
                .iter()
                .any(|op| op == "--inspect-signalrgb")
        );
        let listed = cli(&["--list-effects".into()]).unwrap();
        let items = listed["effects"].as_array().unwrap();
        assert_eq!(
            items[0],
            serde_json::json!({"index":1,"name":"Northern lights"})
        );
        assert!(items.len() > 200);
        let path = std::env::current_dir()
            .unwrap()
            .join("examples/Dawn.prisme-fx.json");
        let data = cli(&["--check-effect".into(), path.to_str().unwrap().into()]).unwrap();
        assert_eq!(data["layers"], 2);
    }
    #[test]
    fn explicit_file_sensor_keeps_zero_and_never_uses_old_or_unsafe_files() {
        use std::time::{Duration, SystemTime};
        use std::{fs, path::Path};
        let file = std::env::temp_dir().join(format!("prisme-{}.sensor", std::process::id()));
        let read = |path: &Path| {
            cli(&[
                "--inspect-file-sensor".into(),
                path.to_str().unwrap().into(),
            ])
            .unwrap()["temperature_c"]
                .clone()
        };
        assert!(read(&file).is_null());
        for (bytes, expected) in [
            (&b"\xef\xbb\xbf0\r\n42"[..], serde_json::json!(0.0)),
            (&b" -3.25\n ignored "[..], serde_json::json!(-3.25)),
            (&b"NaN\n18"[..], serde_json::Value::Null),
            (&[b'1'; 257][..], serde_json::Value::Null),
        ] {
            fs::write(&file, bytes).unwrap();
            assert_eq!(read(&file), expected);
            assert_eq!(fs::read(&file).unwrap(), bytes);
        }
        assert!(read(Path::new(r"\\invalid\share\sample.sensor")).is_null());
        fs::write(&file, b"42.5").unwrap();
        let writer = fs::File::options().write(true).open(&file).unwrap();
        assert!(read(&file).is_null());
        drop(writer);
        assert_eq!(read(&file), serde_json::json!(42.5));
        for time in [
            SystemTime::now() - Duration::from_secs(30),
            SystemTime::now() + Duration::from_secs(30),
        ] {
            fs::File::options()
                .write(true)
                .open(&file)
                .unwrap()
                .set_times(fs::FileTimes::new().set_modified(time))
                .unwrap();
            assert!(read(&file).is_null());
        }
        fs::remove_file(file).unwrap();
    }

    #[test]
    fn closed_output_is_an_error_instead_of_a_panic() {
        let mut buf = [0u8; 1];
        assert!(write_json(&mut buf[..], &serde_json::json!({"ok":true})).is_err());
    }
    #[test]
    fn no_unattended_activation() {
        for args in [
            vec!["--start"],
            vec!["--mesure", "0"],
            vec!["--mesure", "9999999"],
        ] {
            assert!(cli(&args.into_iter().map(str::to_string).collect::<Vec<_>>()).is_err());
        }
    }
}
