# Import SignalRGB settings

Start in local preview. Choose **Settings → SignalRGB profile → Compare** to review the active SignalRGB configuration without replacing anything. You can also compare a named layout from **Local copies**. **Details → Compare** shows the working copy and has no Apply button.

## Review the differences

**Before** shows Prisme’s current settings when you open the comparison. **SignalRGB** shows the saved input. **After** shows the settings Prisme would use, including limits and defaults. A dash means that a value is unavailable or inapplicable. Monitor numbers follow the zero-based source index. The profile’s overall brightness and the effect’s brightness are separate multipliers.

Use the category menu to find the layout, an effect or a device. Filter by **Fidelity** and turn on **Changes** to see differences from known current values. Reference rows keep the original setting keys where there is no matching Prisme control.

For favorites, **Before** and **After** reflect the stars shown in Prisme. An imported favorite stays hidden if you previously muted it. When an effect is no longer an imported favorite, Prisme shows your local favorite choice again. The **SignalRGB** column retains the original flag for each effect.

| Fidelity | Meaning |
| --- | --- |
| Exact | Prisme can use the same setting value. This describes a setting, not a measurement of the lights. |
| Approximate | A conversion, limit or local algorithm can change the result. |
| Reference | Prisme keeps the source setting for inspection. It does not apply that value. |
| Missing | The input is absent, unreadable or incompatible. Check **After** for the fallback. |

**Apply** asks for confirmation in local preview. If the source, working copy or compared settings change during review, open the comparison again. **Back** discards the review. The direct **Import** and **Reload** buttons also ask for confirmation. Loading replaces the working copy and previews its layout and effect with outputs off. **Details → Devices** shows saved positions, angles, strip directions and color corrections. A connected controller can keep a saved zone disabled.

## Keep several layouts

1. Open **Local copies**, enter a unique name of up to 32 characters and choose **Save copy**. There are 16 local slots.
2. To capture another SignalRGB layout, select it in SignalRGB and reload in Prisme. Save it under a different name. The registry stores one active set of local endpoint positions on the reference PC. Device views record visibility and expansion state. They do not contain additional layouts. Prisme never invents coordinates from a profile name.
3. Select a saved copy and choose **Load**. Confirm to replace the working copy. **Other effects** lets you preview another compatible effect from the working copy. Save it under a new name to keep the variant.
4. **Export** writes a new `*.signalrgb.json` file in **Open local files**. The file omits your copy’s name. To add it to another library, enter a new name and choose **Import file**. Loading it is a separate action.

**Delete** removes only the selected named copy. **Restore original profile** removes the working copy and resumes reading SignalRGB. Neither action changes your personal scenes. A startup scene saved in Prisme takes priority on launch. When SignalRGB is available, Prisme checks the copy against the active setup before using it.

## What transfers

- Monitor, frame rate capped at 60 fps, brightness, grid, sidebar, playlist interval, compatible favorites and zone placement. English is the default. Set your language in Prisme.
- Screen Ambience uses the standard canvas, smoothing, blur, horizontal and vertical mirroring, hue and gamma. Gamma accepts a multiplier from 0.3 to 3 or a percentage from 30 to 300. Brightness, saturation and contrast offsets are limited to ±100. Color boost uses a local vibrance adjustment from −100 to +100. It changes muted colors more than saturated colors and leaves gray unchanged. The original rendering algorithm can differ.
- Solid Color uses the saved RGB color. Side To Side becomes a two-color Sweep. Compatible gradient, breathing and spectrum presets use local effects. Supported intensity and speed settings are rounded to whole percentages. Invalid inputs remain available for reference. Missing or incompatible effects fall back to Screen ambience.
- Supported device and endpoint brightness, hue, saturation and mirroring apply per zone. A valid endpoint setting takes priority over its controller. Prisme rounds fractional settings and wraps hue angles within one turn to ±180°. A supported ARGB channel has one straight 40-LED strip in direct or reverse order. Other wiring stays in the archive for reference.
- A unique layout view linked to a zone can show or hide that zone on the canvas. Hiding a zone leaves its lighting state unchanged. Ambiguous views, tray icons, controller frame rates and conflict-handling preferences remain references.
- Fan curves and historical permissions are reference data. Imports never enable audio, macros, fan commands, startup actions or device access. Scripts, accounts, credentials and raw hardware IDs are excluded.

## Start without SignalRGB

If the SignalRGB registry key is missing, Prisme tries the working copy, then a validated `profile.json` next to the executable. With neither file, Prisme can map a single matching keyboard, mouse mat or stand automatically. It leaves unknown channels and ambiguous devices alone. An unreadable or invalid profile needs attention.

Use [`--export-profile`](API.md) while SignalRGB settings are available to back up the active layout. Save the JSON privately as `profile.json` and check it with `--verify-profile`. Keep an existing backup before replacing it. Version 1 requires all 16 zones and a lamp. Version 2 accepts a partial layout or a lamp alone. The file may contain a device fingerprint. It does not replace named copies or personal scenes.

## Files and diagnostics

Keep exports private. Prisme accepts validated local `signalrgb.json` and `*.signalrgb.json` files up to 2 MiB, including working copies from version 0.5. Network shares and redirected files are rejected. Older copies can lack device links and counts of unrecognized fields. Reload from SignalRGB to refresh them.

Close Prisme before changing the working copy from the command line.

| Command | Result |
| --- | --- |
| `Prisme.exe --inspect-signalrgb` | Report counts and conversion limits without saving. The `coverage.fidelity` totals count comparison rows. Detailed values stay in the local interface. |
| `Prisme.exe --import-signalrgb` | Replace the working copy after two matching registry reads. |
| `Prisme.exe --use-live-signalrgb` | Return to the active SignalRGB configuration. |
