# If you change this, read that

One row per subject. Open the code named first, then the guide, then run the check. Nothing here repeats what those files say.

**Checks.** `rust: a:: b::` means `cargo test --locked --offline -- a:: b::`. `phone: a::` adds `--features "mobile-trust-rgb-owner mobile-trust-thermal-owner"`. `win: x` means `python -X utf8 tools\tests\windows\hidden_desktop.py python -X utf8 tools\tests\windows\test_x.py target\debug\prisme.exe` with the [test build](BUILD.md#run-the-windows-ui-tests). `node: x` means `node --test tools/tests/mobile/x.test.mjs`. To run everything at once, use [`run_all.py`](BUILD.md#check-everything-without-hardware).

## Lighting

| If you change | Read first | Also moves | Check |
| --- | --- | --- | --- |
| An animated scene or its drawing | `src/studio.rs` (scene list, `Look`), then the pattern file: `src/art.rs`, `src/geometry.rs`, `src/scapes/`, `src/atelier/` · [Effects](EFFECTS.md) | Its name on screen, in `locales/editor.txt`, `patterns.txt` or `scapes.txt`. Its number, saved in macros and favorites: the lists are chained, so add only after the last scene of `src/atelier.rs`, then update `series` in `src/ui/workbench.rs`. Each file has its own coordinates and helpers: draw like the scenes next to yours. Its name in code, saved in profiles and packs: never rename one. | rust: `studio:: art:: geometry:: scapes:: atelier:: workbench::` |
| Layers, links, curves | `src/layers.rs`, `src/modulation.rs`, `src/ui/layers/` · [Effects](EFFECTS.md) | Pack format, checked against [PACKS.md](PACKS.md) by a test | rust: `layers modulation packs` · win: `06` |
| Sound or motion response | `src/audio.rs`, `src/motion.rs`, `src/ui/sound.rs` · [Audio](AUDIO.md) | Capture needs an explicit yes each time | rust: `audio:: motion:: ui::sound::` · win: `audio07` |
| Screen capture, sampling, blur | `src/capture.rs`, `src/desktop.rs` (first image), `src/runtime/screen.rs` (retry), `src/engine/picture.rs`, `src/runtime/sampling.rs` · [Lighting and layout](INTERFACE.md) | Frame digests in `proof/video-04/`, and the same filter rewritten in `src/engine/picture/benchmark.rs` | rust: `capture:: engine:: sampling desktop::` · [verify_render.py](../tools/verify_render.py) |
| Start, pause, stop, the order of commands | `src/runtime/control.rs` (queue), `src/runtime/tick.rs` (one turn), then the part named in [src](../src/README.md) | Every output, the phone and the local API share this queue | rust: `runtime::` |
| The frame rate or its limit of 60 | `src/runtime/source.rs`, `src/studio.rs` (`fps`), `src/ui/fields.rs` (slider) | The limit is also written in `src/runtime.rs`, `src/ui/actions.rs`, `src/ui/pages.rs` and `src/signal_import/archive/comparison.rs` | rust: `runtime:: studio:: signal_import:: ui::` |

## Devices

| If you change | Read first | Also moves | Check |
| --- | --- | --- | --- |
| Passive cooling inventory | `src/cooling/compatibility.rs`, [model data](../src/cooling/compatibility/models.txt) · [Cooling](COOLING.md#check-device-compatibility) | The catalogue cannot grant write access. Keep LHM snapshots offline. | rust: `cooling::compatibility:: cooling::replay:: cooling_probe` |
| A USB device | `src/usb.rs` (bytes only), `src/hardware.rs` (access) · [Compatibility](COMPATIBILITY.md) | Drawing in `src/ui/hardware_art.rs`, points in `src/paint.rs` | rust: `usb:: hardware:: paint::` |
| The graphics card | `src/evga.rs` (identity, allowed frames), `src/openrgb/stream.rs` (sending thread) · [What Prisme sends](OPENRGB.md#what-prisme-sends-to-the-card) | The same chip does more than lighting. Never allow another register or value without a written source, and never copy OpenRGB code, which is under the GPL. | rust: `evga:: stream:: runtime::`. Then stop: only the person tries it on the real card |
| RAM lighting | `src/vengeance.rs` (recognition, permission, channel), `src/vengeance/bus.rs` (allowed exchanges), `src/openrgb/stream.rs` (sending thread) · [What Prisme sends](OPENRGB.md#what-prisme-sends-to-the-ram) | One bit away from these addresses, a wrong write can stop the PC from starting. Never allow another address, command or length, never scan, and never copy OpenRGB code. | rust: `vengeance:: stream:: runtime::`. Then stop: only the person tries it on the real RAM |
| An OpenRGB server | `src/openrgb.rs`, `src/openrgb_portable.rs` · [OpenRGB](OPENRGB.md) | None | rust: `openrgb` · win: `openrgb` |
| A network light | `src/govee.rs`, `src/lan.rs`, `src/lan/`, `src/runtime/outputs.rs` (start, loss, reconnection) · [Network](NETWORK.md) | [Privacy](PRIVACY.md) lists what leaves the PC | rust: `govee:: lan:: runtime::` · win: `lan06` |
| Fan readings and simulation | `src/cooling.rs`, `src/cooling/readings.rs`, `src/ui/instruments/cooling/` · [Cooling](COOLING.md) | Never writes to hardware | rust: `cooling:: instruments::` · win: `cooling07`, `cooling` |
| **Real fan speeds** | `src/cooling/replay/direct.rs` and its folder, `src/ui/instruments/deck.rs`, `src/ui/instruments/tuning.rs` (curve editor), `src/ui/instruments/deck/phone.rs` (what the phone may change) | Exists only in a build made with [`PRISME_COOLING_DIR`](BUILD.md#build-variants). Keep the 80 °C fallback, the single owner and the hand-back. The 80 °C limit is also written in `src/ui/instruments/tuning.rs`, `src/ui/trust_settings/app.rs`, `mobile/app-frame.mjs`, `mobile/app-curves.mjs` (which also copies the speed calculation) and [REMOTE-TRUST.md](../mobile/REMOTE-TRUST.md). | The `rust:` tests with that variable set. Then stop: only the person tries it on the real fans |
| Applications and processes | `src/monitor/apps.rs` (grouping) and its folder (Windows calls), `src/ui/instruments/apps.rs`, `src/ui/trust_settings/app/usage.rs`, `mobile/app-usage.mjs` · [Who is using the PC](MONITORING.md#see-who-is-using-the-pc) | Read only, without administrator rights. Never read a command line or a window title. The PC page and the phone show the same readings: change both. [Privacy](PRIVACY.md) lists what a phone receives | rust: `monitor::apps instruments::apps` · phone: `trust_settings::` · node: `mobile-app` |
| Sensors and alerts | `src/monitor.rs`, `src/history.rs`, `src/ui/dashboard.rs`, `src/studio/dashboard.rs` (saved card settings) · [Monitoring](MONITORING.md) | | rust: `monitor:: history:: dashboard` · win: `monitor07` |

## Saved data and control

| If you change | Read first | Also moves | Check |
| --- | --- | --- | --- |
| A field saved in a profile | `src/studio.rs` (`Look`), `src/studio/library.rs` (`Library`), `src/profile.rs` | Old files must still open: old samples live in `tools/tests/fixtures/` | rust: `studio:: profile:: legacy` |
| SignalRGB import | `src/signal_import.rs` and its folder · [Import](IMPORT-SIGNALRGB.md) | | rust: `signal_import:: settings::` · win: `import07`, `settings` |
| Snapshots and restore | `src/backup/snapshots.rs` and its folder · [Snapshots](SNAPSHOTS.md) | A new saved file needs a `Target` and a higher `MAX_FILES` in `data.rs`, and a row in the guide | rust: `backup::` · win: `snapshots07` |
| Macros and rules | `src/rules.rs` and its folder, `src/ui/library/macros.rs`, `src/ui/actions/automation.rs` (what runs in the window) · [Macros](MACROS.md) | The list shown on screen in `src/ui/library/macros/details.rs`, and the phone's own words for it in `mobile/app-rules.mjs`. The JSON sample in the guide is read by a test | rust: `rules:: macros actions::` · win: `macros06`, `rules07` |
| Local API or MCP | `src/local_api.rs` and its folder · [API](API.md) | Scene names and numbers are public | rust: `local_api::` · win: `api`, `mcp07` |

## Windows and phone

| If you change | Read first | Also moves | Check |
| --- | --- | --- | --- |
| A page, a panel, a button | [src/ui/README.md](../src/ui/README.md) · [Design](../DESIGN.md) | Drawing and mouse use the same regions. Check every language and width. Its picture, if the README or a guide shows it: they are all in `docs/images/`. | rust: `ui::` · win: `studio`, `ui`, `workspace` |
| Text on screen | `src/i18n.rs`, `locales/` · [Languages](LANGUAGES.md) | One line per text, 23 columns split by a vertical bar, French first. A forgotten line shows French to everyone. | rust: `i18n::` |
| The phone app | [mobile/README.md](../mobile/README.md) | Page, route and Windows action change together | node: `mobile-app` · phone: `mobile_trust:: trust_settings::` |
| Pairing, sign-in, private route | `src/mobile_trust.rs` and its folder · [Trusted phones](../mobile/REMOTE-TRUST.md) | Never widen what a phone may do without the owner | phone: `mobile_trust::`, with `mobile-trust-panel-lab` added to the features · `run_all.py lab phone` |

## Building and shipping

| If you change | Read first | Check |
| --- | --- | --- |
| A Cargo feature or `build.rs` | [Build variants](BUILD.md#build-variants) | `run_all.py lint rust lab`, then a build of the phone app alone, which it leaves out |
| The updater | [Update](UPDATE.md) | `pwsh tools\tests\test_update_local.ps1` |
| A tool | [tools/README.md](../tools/README.md) | Its row in [tools/tests](../tools/tests/README.md) |
| What runs on a pull request | [On each pull request](BUILD.md#on-each-pull-request), `.github/workflows/` | The same groups on this PC: `run_all.py lint rust lab phone tools`. A new file that a build or a test reads must match the path selector in `pr.yml`. Check the required `PR gate` and repeat affected Windows tests locally. |
