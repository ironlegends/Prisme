# Build and test on Windows

Use Windows 11 x64, PowerShell 7, Rust for `x86_64-pc-windows-msvc`, rustfmt, Clippy, the MSVC C++ build tools and the Windows SDK. The 0.8.2 package uses Rust 1.100.1. Run commands from the repository root.

## Build the app

```powershell
.\tools\build.ps1
```

This development build omits phone access and physical fan control. The script checks formatting, treats Clippy warnings as errors, runs the default tests and builds `target\release\prisme.exe`. It uses `Cargo.lock`, remaps local source paths in the release and reports a SHA-256 digest. An existing project toolchain under `.local\rust\bin` takes precedence. Use `-Offline` with a populated Cargo cache. A fresh build can download dependencies.

The project toolchain uses `CARGO_HOME` if set and defaults to `.local/cargo`. For an offline build, set `CARGO_HOME` to the absolute path of a populated cache.

A fresh setup starts in local preview. It does not install anything. Only one Prisme runs at a time: with a copy already open, this one only brings that window forward. Closing the installed copy stops its outputs, so leave that step to the person at the PC. Keep an existing `profile.json` and any optional [OpenRGB](OPENRGB.md) installation in place. See [Offline update and rollback](UPDATE.md) for the separate, hash-checked update script.

## Windows ZIP

Build one `Prisme.exe` with lighting, Cooling and both phone features. In a fresh build shell, set `PRISME_COOLING_DIR` to the local folder containing the [two verified modules](../third-party/PawnIO.Modules/BUILDING.md). Leave `PRISME_COOLING_TRIAL` unset. Use a clean release target and the same path remapping as `tools/build.ps1`, including the module directory.

Use the Rust toolchain above and an ordinary PowerShell session at the source root. First populate the dependency cache with `cargo fetch --locked` if needed. Set `PRISME_COOLING_DIR` to an absolute local directory. Leave `CARGO_TARGET_DIR` unset for these example paths. This example builds the software without installing it.

```powershell
if (!$env:PRISME_COOLING_DIR -or $env:PRISME_COOLING_TRIAL) { throw 'Check the cooling inputs.' }
if ($env:CARGO_TARGET_DIR) { throw 'Use the default target folder for this example.' }
$env:CARGO_ENCODED_RUSTFLAGS = @(
    "--remap-path-prefix=$PWD=/prisme"
    "--remap-path-prefix=$env:USERPROFILE=/home"
    "--remap-path-prefix=$env:PRISME_COOLING_DIR=/modules"
) -join [char]31
cargo build --frozen --release --bin prisme --features "mobile-trust-rgb-owner mobile-trust-thermal-owner"
if ($LASTEXITCODE) { throw 'Release build failed.' }
Get-FileHash .\target\release\prisme.exe
```

Build the first-run guide against that exact executable. Windows 11 includes the .NET Framework compiler it uses. The guide embeds the studio SHA-256, the OpenRGB pins from [the preparation tool](../tools/prepare_openrgb.py) and its own [English and French labels](../locales/start.txt).

```powershell
.\tools\build-start.ps1 -Prisme .\target\release\prisme.exe -Output .\target\release\Prisme-Start.exe
```

Keep both executables together. Include the [verified filter](OPENRGB.md#prepare-the-portable-kit) as `tools\Prisme.json`. Rebuild the guide if the studio changes. The offline updater replaces only the studio.

## Build variants

These are development and test configurations. The Windows ZIP uses the Owner configuration. Use a separate `CARGO_TARGET_DIR` for each variant to avoid rebuilding everything.

| Build | How | What it adds |
| --- | --- | --- |
| Ordinary | No feature | Lighting, automations, monitoring and fan curve simulation |
| Test | `--features studio-lab` | An isolated window class, no hardware output. Used by the window tests |
| Phone app | `--features "mobile-trust-rgb-owner mobile-trust-thermal-owner"` | [Private phone app](../mobile/README.md) |
| Phone lab | The same two, plus `mobile-trust-panel-lab` | Disposable accounts for the phone tests. A light action from the phone page can still reach a configured Govee light |
| Owner | The phone app features, with `PRISME_COOLING_DIR` set | Real fan speeds on the very few PC setups it supports, described in `src/cooling/replay/direct.rs` |

`PRISME_COOLING_DIR` is a folder that holds the PawnIO modules `IntelMSR.bin` and `LpcIO.bin`. The build embeds them. The source archive contains the corresponding source files, without binaries. The variable has no effect with `studio-lab`. `PRISME_COOLING_TRIAL=1` turns that build into a qualification trial that moves real fans: only the person at the PC runs it. `gpu-sensor` is a [separate sensor build](COOLING.md), and `cooling-lab` only unlocks the simulated supervisor test. The other features in `Cargo.toml` belong to earlier phone pilots or to one of these builds.

The ZIP also contains `tools\update-local.ps1`, `tools\prepare_openrgb.py`, the user guides, examples, notices for all included components and a build record with executable hashes. Verify both a fresh install and a 0.7.0 update and rollback with disposable settings. Do not bundle a configured worker, scheduled task, driver, phone origin, credentials or profiles. Ship the [module sources, headers and license](../third-party/PawnIO.Modules/BUILDING.md), both cooling tables and all notices with the ZIP. Offer the complete matching source archive alongside it. Worker maintenance is [separate](COOLING.md#existing-installations).

## Check everything without hardware

```powershell
python -X utf8 tools\tests\run_all.py
```

One command runs every check that needs no light, no fan and no phone, then lists what passed, what failed and what did not run. The number of ignored Rust tests follows each step. Add group names to run only those. Full logs go to `target\tests\`. The installed Prisme keeps running, and nothing is sent to a device.

| Group | What it checks | Needs |
| --- | --- | --- |
| `lint` | Format, then Clippy on the ordinary, owner, phone lab, window-test and sensor/simulated-supervisor builds | Rust |
| `rust` | Ordinary (sensor and simulated supervisor) and owner tests; type-check the cooling trial without running it | Rust |
| `lab` | Tests of the phone lab build and of the trusted phones panel. Then pairing, sign-in, revocation and typed edits on the earlier phone page, with real answers from Rust | Rust. For the page, Node, Playwright 1.66, Chrome and Git. An unlocked PC with its screen on for one step |
| `phone` | The phone app and the earlier page in WebKit, against a simulated PC | Node, Playwright 1.66 with its WebKit |
| `tools` | Saved measurements, video helpers, OpenRGB package, updater, first phone pilot | Python with OpenCV, NumPy and psutil. PowerShell 7.2. The two official OpenRGB files. For the pilot, the same tools as `lab` |
| `windows` | The window tests below | Rust, Python with psutil. An unlocked PC with its screen on for two of them |

Check the individual results, including skips. In particular, an unavailable desktop can skip the native window check even when the group succeeds. The test build has no step of its own for Rust tests: the phone lab holds them all. For these tests the owner build uses empty hardware modules: its tests run, but that program cannot drive a fan. It contains the phone app, so the phone app build is not checked on its own.

### On each pull request

The [pull request workflow](../.github/workflows/pr.yml) selects checks by changed path. Guides alone need no build, except for the two guides read by Rust tests.

Use a fork and submit a pull request to `main`. GitHub tests the proposed merge on hosted runners. The `PR gate` requires the path selector and every selected job to succeed. A missing, failed or cancelled required job blocks the gate. Local results help reproduce failures and cannot substitute for that check.

Protect `main` against deletion, force pushes and direct updates. Require `PR gate` from GitHub Actions, resolve review threads and use squash merges. Review any changes to the gate itself before relying on its result.

Before approving a run from an external contributor, review the workflow and any scripts it invokes. Require a maintainer to approve runs from outside contributors. Keep [GitHub’s fork safeguards](https://docs.github.com/en/actions/reference/security/secure-use) enabled. Never run a contributor’s code with repository secrets, write permissions or a self-hosted runner. Check changed links and run affected Windows tests on a hidden desktop.

| Workflow | Groups | Starts with a change to |
| --- | --- | --- |
| [Rust](../.github/workflows/rust.yml) | `lint`, `rust` and `lab`, side by side | Rust code and embedded files, including the phone app |
| [Phone app](../.github/workflows/phone.yml) | `phone`, on Linux | `mobile/`, its tests and the routes that serve it |
| [Tools](../.github/workflows/tools.yml) | `tools` | `tools/`, `proof/` and the code of the first phone pilot |

The workflows request read-only repository access, use no repository secrets and publish nothing. A new push cancels the previous run.

The Rust workflow skips the dependency cache on fork pull requests. On `main`, maintainers can warm the three caches with **Actions → Rust → Run workflow**. Cache only public inputs and build outputs. Never include credentials, personal settings or owner modules. Every selected check still runs on a cache hit.

Hosted runners skip the OpenRGB package test. To run it locally, place the verified `portable.zip` and `catalog.json` in `.local/openrgb04/` and run the `tools` group. See the [test index](../tools/tests/README.md).

Other checks need a suitable PC: the window tests, the tests that need a real display or GPU, and anything with real lights, fans or a real iPhone.

## Run the Windows UI tests

[`hidden_desktop.py`](../tools/tests/windows/hidden_desktop.py) runs one window test on a separate, invisible Windows desktop. Your screen, keyboard and mouse stay free. Use Python 3.11 or later and the test build:

```powershell
cargo build --locked --features studio-lab
python -X utf8 tools\tests\windows\hidden_desktop.py python -X utf8 tools\tests\windows\test_ui.py target\debug\prisme.exe
```

The scripts use a temporary settings directory and check the lab window class before automating it. `test_tray` is the exception. It opens the tray menu next to the mouse, so it needs the real desktop for about ten seconds. Run it without `hidden_desktop.py`, once the person at the PC agrees.

The lab UI blocks hardware sync and private media capture. It can still read attached devices, local profiles and the desktop. Use generated scenes for screenshots.

For a hardware-free smoke check, run `.\target\debug\prisme.exe --fixture | ConvertFrom-Json`. This lab-only command renders a generated gradient on five virtual USB controllers without loading a profile, enumerating hardware, capturing a screen or sending data to a device. Expect 489 samples, 30 encoded reports and a 40-color strip. Unlike this check, `--synthetic` uses the machine’s inventory and layout.

Additional checks have specific prerequisites. The [test index](../tools/tests/README.md) lists them all by subject.

- [Settings](../tools/tests/windows/test_settings.py) can read an existing SignalRGB configuration with `--profil-pc`. [Cooling](../tools/tests/windows/test_cooling.py) uses test files and read-only profiles.
- [SDK tests](../tools/tests/windows/test_openrgb.py) use loopback. Run them only when the test port is free. No driver installation is part of this build.
- [Updater checks](../tools/tests/test_update_local.ps1) use text fixtures in a temporary directory on a fixed drive. Run with PowerShell 7.2 or later. The script does not launch a real executable from the fixtures.
- [Filter comparison](../src/engine/picture/benchmark.rs) uses generated pixels. Run `cargo test --release --locked --offline compare_screen_filters -- --ignored --nocapture --test-threads=1` on an idle PC. It checks both grids against the scalar implementation and times filtering only.
- [Video comparison](../tools/verify_render.py) requires OpenCV, NumPy and the matching local reference file. It checks the video digest and renders off-screen on a compatible GPU. The file is not distributed.
- [Saved measurements](../tools/tests/test_openrgb_measurements.py) can be checked offline with `python tools/tests/test_openrgb_measurements.py`. It compares the video and executable digests, counter differences, CPU, memory and network observations in `proof/`.
- [Process sampling](../tools/monitor_network.py) requires `psutil`. Active video playback, elevated modules and live LED tests are separate operations.
- To list host-dependent tests, use `cargo test --locked --offline -- --ignored --list`. Read their requirements before selecting an individual test.

[Design system](../DESIGN.md) · [Commands and API](API.md) · [Validation results](validation/README.md) · [Back to the guide](README.md)
