---
name: "Prisme"
description: "Native Windows controls for lighting, layouts and monitoring."
colors:
  bg: "#070c11"
  panel: "#151d26"
  box: "#222d39"
  soft: "#b6cbdd"
  muted: "#9bb2c5"
  ink: "#f6f9fe"
  line: "#23313e"
  control-line: "#526c83"
  accent: "#8dd9ff"
  gold: "#ffc377"
  danger: "#ff91a2"
  sky: "#88eacd"
  selected-nav: "#272e37"
  selected-tab: "#394d5e"
  hover: "#394d5e"
  pressed: "#49617a"
  primary-hover: "#e1e1e1"
  primary-pressed: "#b8b8b8"
  rail: "#10161e"
typography:
  heading:
    fontFamily: "Segoe UI Semibold"
    fontSize: "21px"
    fontWeight: 600
  title:
    fontFamily: "Segoe UI Semibold"
    fontSize: "17px"
    fontWeight: 600
  output:
    fontFamily: "Segoe UI"
    fontSize: "15px"
    fontWeight: 650
  edit:
    fontFamily: "Segoe UI"
    fontSize: "15px"
    fontWeight: 400
  action:
    fontFamily: "Segoe UI"
    fontSize: "14px"
    fontWeight: 650
  label:
    fontFamily: "Segoe UI Semibold"
    fontSize: "14px"
    fontWeight: 600
  button:
    fontFamily: "Segoe UI"
    fontSize: "14px"
    fontWeight: 500
  hint:
    fontFamily: "Segoe UI"
    fontSize: "14px"
    fontWeight: 400
  value:
    fontFamily: "Segoe UI Semibold"
    fontSize: "13px"
    fontWeight: 600
  meta:
    fontFamily: "Segoe UI"
    fontSize: "13px"
    fontWeight: 400
  count:
    fontFamily: "Segoe UI Semibold"
    fontSize: "12px"
    fontWeight: 600
  workspace:
    fontFamily: "Segoe UI Semibold"
    fontSize: "16px"
    fontWeight: 600
  effect:
    fontFamily: "Segoe UI Semibold"
    fontSize: "22px"
    fontWeight: 600
rounded:
  panel: "16px"
  equipment: "15px"
  tile: "14px"
  output: "11px"
  control: "9px"
  value: "6px"
  transport: "7px"
  combo: "6px"
  quick: "11px"
spacing:
  gap: "14px"
  inspector: "18px"
  pad-wide: "22px"
  pad-compact: "16px"
  workspace: "12px"
  quick: "8px"
components:
  primary:
    backgroundColor: "{colors.ink}"
    textColor: "{colors.bg}"
    typography: "{typography.action}"
    rounded: "{rounded.transport}"
    height: "36px"
    width: "130px"
  button:
    backgroundColor: "{colors.box}"
    textColor: "{colors.ink}"
    typography: "{typography.button}"
    rounded: "{rounded.transport}"
    height: "42px"
    width: "152px"
  quiet:
    textColor: "{colors.soft}"
    typography: "{typography.button}"
    rounded: "{rounded.transport}"
    height: "25px"
    width: "125px"
  danger:
    textColor: "{colors.danger}"
    typography: "{typography.button}"
    rounded: "{rounded.transport}"
    height: "36px"
  nav:
    backgroundColor: "{colors.selected-nav}"
    textColor: "{colors.ink}"
    typography: "{typography.label}"
    rounded: "{rounded.control}"
    width: "178px"
    height: "32px"
  tab:
    backgroundColor: "{colors.selected-tab}"
    textColor: "{colors.ink}"
    typography: "{typography.action}"
    rounded: "{rounded.transport}"
    height: "36px"
  search:
    backgroundColor: "{colors.box}"
    textColor: "{colors.ink}"
    typography: "{typography.edit}"
    rounded: "{rounded.control}"
    height: "40px"
  output:
    backgroundColor: "{colors.panel}"
    textColor: "{colors.ink}"
    rounded: "{rounded.output}"
    typography: "{typography.output}"
  tile:
    backgroundColor: "{colors.panel}"
    textColor: "{colors.ink}"
    typography: "{typography.label}"
    rounded: "{rounded.tile}"
  equipment:
    backgroundColor: "{colors.panel}"
    textColor: "{colors.ink}"
    typography: "{typography.label}"
    rounded: "{rounded.equipment}"
  quick:
    backgroundColor: "{colors.panel}"
    textColor: "{colors.ink}"
    typography: "{typography.value}"
    rounded: "{rounded.quick}"
---
# Prisme design system

## Overview

Start with the task the person came to do. In Lighting, show the current effect and the devices that receive it. Make the active monitor, selected output and sync state easy to distinguish. The player stays visible across pages.

The app draws its own native Win32 controls. The front matter records measurements and colors. [Prisme’s drawing code](src/ui/design.rs) and [control layout](src/ui/layout.rs) define the running application.

## Color and text

- Use the darkest surface around the canvas. Use slate for tool panels and secondary controls. Reserve the light primary button for the main playback action.
- Pair status colors with words. Mint indicates active output. Amber marks a pending change or connection. Coral flags a problem or destructive action. Local preview and pause use muted text.
- Use a white edge for scene selection and a light-blue edge for keyboard focus. Mark the active device in light blue with white handles. Other selected devices use mint.
- Use Segoe UI for labels and numbers, Segoe UI Semibold for emphasis and Segoe Fluent Icons for controls. Retain names supplied by users or devices. Give each localized control a meaningful name even when its visible label is shortened.

## Layout

All sizes use logical pixels at 96 DPI. Check the 950 × 696 minimum and the 1,344 × 836 reference window. Use the same scaling for drawing and hit testing.

| Region | Behavior |
| --- | --- |
| Navigation | A 200 px rail can collapse to 64 px. Below 1,150 px the compact rail opens a destination list. Keep Settings at the bottom. |
| Header | Group back, title, undo, redo and save. Keep the current engine state next to the information button. |
| Lighting | Share one canvas between Effect and Layout. Leave 12 px around it. The inspector is 288 px wide and expands to 324 px at 1,650 px. |
| Player | Keep screen selection immediately before brightness. Preserve the 80 px player and the help line above it when space is tight. |
| Other tools | Keep the preview, selected item and editor together. Use a separate detail view for settings that do not fit. |

## Interaction

- [Screens and placement](docs/INTERFACE.md) use a monitor diagram, named silhouettes, isolate, handles and precise fields. Keep visual guides separate from actual output selection.
- The preview represents computed colors. Device counters describe commands. A visible result requires observation of the light itself.
- [Cooling](docs/COOLING.md) keeps readings, saved settings and simulation results distinct. Show a dash for unavailable readings. Preserve measured zeroes.
- [Animation curves](docs/EFFECTS.md) support point dragging and numeric entry. Group one continuous drag into one undo step. Use brief transitions and respect reduced motion.
- Expose numeric editing through click, Enter or F2. Esc cancels field edits. Preserve text editing shortcuts. Show valid bounds on error.
- Disable unavailable actions and explain the reason. Ask before activation or replacement. Keep media, networking and device permissions out of imported profiles.

[Product principles](PRODUCT.md) · [User guide](docs/README.md)
