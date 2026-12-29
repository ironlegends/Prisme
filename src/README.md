# src: the Windows app

Two threads matter. The window thread (`ui.rs`) draws and handles clicks. The engine thread (`runtime.rs`) reads the screen, computes colors and writes to devices. They exchange a `Command` one way and a `View` the other way.

Print the label of every file in a folder: `git grep -m1 "^//! " -- src/cooling`. Tests sit next to the code, in `mod tests` or `tests.rs`.

| Area | Start with | Then |
| --- | --- | --- |
| Entry point and command line | `main.rs` | `desktop.rs` display session, lock and power state |
| Engine loop | `runtime.rs` state, conflicts, loading | `runtime/tick.rs` one turn of the loop, `runtime/control.rs` command queue and thread, `runtime/source.rs` what plays, `runtime/screen.rs` screen capture, `runtime/outputs.rs` devices, `runtime/sampling.rs` colors, `runtime/view.rs` what the window sees, `runtime/mobile.rs` typed phone commands |
| Image to colors | `engine.rs` | `capture.rs` screen, `engine/picture.rs` filter, `grade.rs`, `hd.rs`, `motion.rs`, `audio.rs` |
| Scenes and saved looks | `studio.rs` scene list, `Look` | `studio/draw.rs` color of a point, `studio/library.rs` saved profiles, `studio/dashboard.rs` sensor card settings, `studio/packs.rs`, `studio/plans.rs`, `layers.rs`, `modulation.rs`, `effects.rs` file exchange |
| Drawn patterns | `art.rs` | `geometry.rs`, `scapes.rs` list and `scapes/` drawings, `atelier.rs` list and `atelier/` drawings |
| Outputs | `hardware.rs` USB access | `usb.rs` bytes, `evga.rs` graphics card, `vengeance.rs` RAM, `openrgb*.rs` other devices, `govee.rs`, `lan.rs` network, `paint.rs` and `balance.rs` per-light edits |
| Cooling | `cooling.rs` | `cooling/compatibility.rs` passive inventory, `cooling/readings.rs` sensors, `cooling/replay/direct.rs` real control, only in the owner build |
| Sensors | `monitor.rs` | `monitor/gpu.rs`, `history.rs`, `processes.rs` |
| Settings from SignalRGB | `signal_import.rs` | `profile.rs` layout, `signal_import/archive.rs` |
| Backups | `backup.rs` | `backup/snapshots.rs`, `local_file.rs` safe file access |
| Macros | `rules.rs` | `rules/` conditions, playback, files |
| Local control | `local_api.rs` | `local_api/mcp.rs` |
| Phone access | `mobile_trust.rs` | `mobile_trust/vault.rs` approved phones, `mobile_trust/router.rs`, `mobile_trust/router/app.rs`, `mobile_origin.rs`. Earlier pilots: `mobile_studio.rs`, `mobile_pairing.rs`, `mobile_telemetry.rs` |
| Languages | `i18n.rs` | `../locales/` |
| Windows | [ui/README.md](ui/README.md) | |
| Old formats, read but never run | `face.rs`, `games.rs`, `hud.rs`, `timeline.rs` | Keep them so old profiles still open |

Before a change, open [docs/CONTEXT.md](../docs/CONTEXT.md).
