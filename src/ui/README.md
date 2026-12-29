# src/ui: windows, pages and controls

Native Win32, no web view. Each page describes its controls once. The same description draws them and routes the mouse, so change the page, not two places. Colors, sizes and wording follow [DESIGN.md](../../DESIGN.md).

Print every label: `git grep -m1 "^//! " -- src/ui`.

| You want to change | Open |
| --- | --- |
| Window, messages, timer | `../ui.rs`, `native.rs` Win32 controls, `dpi.rs` scaling |
| What a page contains | `layout.rs` controls and grid, `pages.rs` page drawing, `shell.rs` navigation and player |
| What a click does | `actions.rs`, then the `click` function of the page. `actions/automation.rs` for shortcuts, rules and the rotation of profiles |
| State kept while the app runs | `state.rs` whole window, `workbench.rs` studio history and favorites |
| Colors, fonts, icons, basic drawing | `design.rs`, `corners.rs`, `transitions.rs`, `hardware_art.rs` device pictures |
| Lighting page | `cards.rs` effect cards, `fields.rs` settings, `editors.rs`, `grade_panel.rs`, `pigments.rs` hue wheel of the two colors, `picker.rs` with `picker/menu.rs` lists and `picker/palette.rs` exact color |
| Layers and sound | `layers.rs`, `layers/animation.rs`, `sound.rs` |
| Devices and layout | `devices/outputs.rs` Devices page, `devices/placement.rs` layout page, `devices.rs` LED painting page, keyboard, lamp and clicks, `devices/arrange.rs` moving zones, `devices/shapes.rs` their outline, other `devices/` files by name, `plans.rs` |
| OpenRGB and network panels | `openrgb_panel.rs`, `direct_panel.rs`, `lan.rs` |
| Cooling and sensors | `instruments.rs`, `instruments/cooling.rs` cards, `instruments/cooling/simulation.rs`, `instruments/deck.rs` real fans, `instruments/tuning.rs` their curves, `dashboard.rs` |
| Profiles, packs, macros | `library.rs`, `library/` |
| Settings and SignalRGB | `settings.rs`, `settings/`, `details.rs` |
| Phones | `trust_settings.rs` page, `trust_settings/app.rs`, `trust_settings/lights.rs`, `trust_settings/profiles.rs` and `trust_settings/rules.rs` what the phone app asks the PC to do, `trust_owner_lab.rs` shared panel, `mobile.rs` earlier pilot |
| Notification area, file dialogs | `tray_menu.rs`, `file_dialog.rs` |

Check: `cargo test --locked --offline -- ui::`, then the matching window test in [tools/tests](../../tools/tests/README.md).
