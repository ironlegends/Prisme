# tools/tests: checks that run outside `cargo test`

`python -X utf8 tools/tests/run_all.py` runs all of them that need no hardware, with the Rust tests, and lists what did not run. Add `lint`, `rust`, `lab`, `phone`, `tools` or `windows` to run only those groups. See [Build and test](../../docs/BUILD.md#check-everything-without-hardware).

Rust unit tests live next to the code in `src/`. Run every command from the repository root. The first lines of each file give its details.

For an isolated test profile, set `PRISME_MOBILE_LAB_PLAYWRIGHT` to the absolute path of Playwright’s `index.mjs`. On Windows the default is `%APPDATA%\npm\node_modules\playwright\index.mjs`.

## Offline, safe at any time

| Test | Command | Needs |
| --- | --- | --- |
| Phone app against a simulated PC | `node --test tools/tests/mobile/mobile-app.test.mjs` | Playwright |
| Earlier phone page | `node --test tools/tests/mobile/mobile-trust-client.test.mjs` | Playwright |
| Token and owner labs | `node --test tools/tests/mobile/mobile-token-lab.test.mjs tools/tests/mobile/mobile-readonly-owner.test.mjs` | Node |
| Saved measurements in `proof/` | `python tools/tests/test_openrgb_measurements.py` | Python |
| Video comparison helpers | `python tools/tests/test_video_measurements.py`, `python tools/tests/test_video_playback.py` | OpenCV, NumPy, psutil |
| OpenRGB package preparation | `python tools/tests/test_prepare_openrgb.py` | The two official files in `.local/openrgb04/` |
| Updater | `pwsh tools/tests/test_update_local.ps1` | PowerShell 7.2 |
| First-run guide | `python tools/tests/windows/hidden_desktop.py pwsh -NoProfile -File tools/build-start.ps1 -Test` | Windows 11 x64, PowerShell 7 |
| Cooling task selection | `pwsh tools/tests/test_cooling_task.ps1` | Inert task fixtures, PowerShell 7 |
| Fan supervisor simulation | `cargo test --locked --offline --features cooling-lab --test cooling-supervisor-mock` | Rust |

## Window tests, in `windows/`

They open the isolated test build, never the installed Prisme, and send it window messages. `hidden_desktop.py` runs one of them on an invisible desktop, so your screen and mouse stay free. Build the test build once, then pass its path. See [Build and test](../../docs/BUILD.md#run-the-windows-ui-tests).

`python -X utf8 tools/tests/windows/hidden_desktop.py python -X utf8 tools/tests/windows/test_ui.py target/debug/prisme.exe`

Two tests run separately. `test_tray` needs the real desktop. For `test_openrgb_portable`, use a non-elevated session, an unlocked PC with its display on, the official ZIP and catalog, and a free loopback port 6742. The lab disables device detection. Prisme refuses to start the server while the display is off, even on a hidden desktop.

| Subject | Files |
| --- | --- |
| Start, tray, whole studio | `test_ui`, `test_tray`, `test_studio`, `test_workspace`, `test_idle`, `test_06` |
| Lighting, sampling, sound | `test_sampling07`, `test_audio07`, `test_packs07` |
| Devices and outputs | `test_placement`, `test_plans`, `test_lan06`, `test_openrgb`, `test_openrgb_ui`, `test_openrgb_portable` |
| Cooling and sensors | `test_cooling`, `test_cooling07`, `test_monitor07` |
| Profiles and settings | `test_settings`, `test_import07`, `test_snapshots07` |
| Macros and local control | `test_macros06`, `test_rules07`, `test_api`, `test_mcp07` |
| Shared gestures, also a first check | `studio_windows.py` |

## Phone tests with a real server, in `mobile/`

These need the arguments or environment variables named in their first lines. Without them, the `.test.mjs` files skip. `run_all.py` passes them, once per mode, except the waiting time of `-VerifyInvitationExpiry` and `PRISME_TRUST_ENGINE=webkit`, which needs an isolated browser.

| Test | What it proves |
| --- | --- |
| `mobile-trust-wire.e2e.mjs` | Pairing, sign-in and revocation over local TLS, with virtual passkeys |
| `mobile-trust-presentation.e2e.mjs` | The read-only page with real Rust answers |
| `mobile-offline-acceptance.ps1` | The first pairing pilot: the token, page and QR suites together, with a temporary certificate and the [lab program](../mobile-native-lab/README.md), built from this repository |
| `mobile-token-wire.test.mjs`, `mobile-ui-loopback.test.mjs`, `mobile-studio-qr.test.mjs` | One suite of that pilot at a time |

## Rust tests that wait for a reason

`git grep -n "ignore = " -- src` lists them with their reason.

- **Your own data:** they read your saved settings, the Windows registry or your sensors. Nothing starts them for you.
- **A display or a GPU:** they capture or draw on the real desktop.
- **Helpers:** another test starts them. `run_all.py` also runs the two that check the trusted phones panel.

`*-fixture.*`, `mobile-token-lab.mjs`, `mobile-ui-loopback.mjs` and `mobile-readonly-owner.mjs` are the simulated PC and servers used by these tests. `fixtures/` holds old profiles that Rust tests reopen.
