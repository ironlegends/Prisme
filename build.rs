use std::os::windows::process::CommandExt;
use std::{env, path::PathBuf, process::Command};

fn icon() -> Vec<u8> {
    // Un prisme à trois facettes, au format DIB de l'icône Win32.
    let n = 64;
    let mut buf = vec![0, 0, 1, 0, 1, 0, n, n, 0, 0, 1, 0, 32, 0];
    let dim = i32::from(n);
    for field in [
        40 + dim * dim * 4 + dim * dim / 8,
        22,
        40,
        dim,
        dim * 2,
        0x200001,
        0,
        dim * dim * 4,
        0,
        0,
        0,
        0,
    ] {
        buf.extend(field.to_le_bytes());
    }
    for y in (0..dim).rev() {
        for x in 0..dim {
            let r = (x - 32).abs();
            let px: [u8; 4] =
                if (r - 18).max(0).pow(2) + ((y - 32).abs() - 18).max(0).pow(2) > 14 * 14 {
                    [0; 4]
                } else if (10..52).contains(&y) && 2 * r <= y - 9 {
                    if x < 31 && x > 31 - (y - 11) / 4 {
                        [159, 237, 78, 255]
                    } else if x > 32 {
                        [245, 123, 129, 255]
                    } else {
                        [239, 213, 66, 255]
                    }
                } else {
                    [36, 25, 19, 255]
                };
            buf.extend(px);
        }
    }
    buf.resize(buf.len() + (dim * dim / 8) as usize, 0);
    buf
}
fn main() {
    // Local build for a qualified PC. The standard build has no actuator.
    for key in ["PRISME_COOLING_DIR", "PRISME_COOLING_TRIAL"] {
        println!("cargo:rerun-if-env-changed={key}");
    }
    println!("cargo:rustc-check-cfg=cfg(prisme_cooling)");
    println!("cargo:rustc-check-cfg=cfg(prisme_cooling_trial)");
    println!("cargo:rustc-check-cfg=cfg(prisme_live)");
    if env::var_os("PRISME_COOLING_DIR").is_some()
        && env::var_os("CARGO_FEATURE_STUDIO_LAB").is_none()
    {
        println!("cargo:rustc-cfg=prisme_cooling");
        if env::var("PRISME_COOLING_TRIAL").as_deref() == Ok("1") {
            println!("cargo:rustc-cfg=prisme_cooling_trial");
        } else {
            println!("cargo:rustc-cfg=prisme_live");
        }
    }
    // L’éclairage de la RAM ouvre un second Prisme en administrateur. Au démarrage, ses DLL viennent toutes de
    // System32, jamais du dossier de Prisme.exe, que tout programme peut modifier : le manifeste écarte les
    // redirections, et les trois DLL qui en chercheraient d’autres dans ce dossier attendent leur premier appel.
    for arg in [
        "/DEPENDENTLOADFLAG:0x800",
        "/MANIFEST:EMBED",
        "/DELAYLOAD:d3d11.dll",
        "/DELAYLOAD:dxgi.dll",
        "/DELAYLOAD:wtsapi32.dll",
        "delayimp.lib",
    ] {
        println!("cargo:rustc-link-arg-bins={arg}");
    }
    println!("cargo:rerun-if-changed=build.rs");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let kits = PathBuf::from(env::var_os("ProgramFiles(x86)").unwrap_or_default())
        .join("Windows Kits/10/bin");
    let rc = std::fs::read_dir(kits)
        .into_iter()
        .flatten()
        .flatten()
        .map(|d| d.path().join("x64/rc.exe"))
        .filter(|f| f.is_file())
        .max();
    if let Some(rc) = rc {
        std::fs::write(out.join("prisme.ico"), icon()).unwrap();
        std::fs::write(out.join("prisme.rc"), "1 ICON \"prisme.ico\"\r\n").unwrap();
        let status = Command::new(rc)
            .creation_flags(0x08000000)
            .current_dir(&out)
            .args(["/nologo", "prisme.rc"])
            .status()
            .unwrap();
        assert!(status.success());
        println!("cargo:rustc-link-arg={}", out.join("prisme.res").display());
    }
}
