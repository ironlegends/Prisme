# Changelog

## 0.8.2 (2026-12-29)

### Added

- The Windows package includes lighting, Cooling and paired iPhone control. The desktop updater keeps the existing cooling worker and settings in place.
- Pair one Govee LAN light for the session and map screen regions to supported DreamView zones or local segments.
- Inspect fan and pump support by device family. Supervised single-fan control requires a separate, qualified installation and stays off after an update.

### Fixed

- WLED and DDP skip late frames after a delayed route check.
- The six-output worker can restore its previous settings after a fault while the process and driver remain available.
- The cooling catalogue identifies the P8Z68-V PRO as an ASUS board.

## 0.8.1 (2026-12-28)

### Added

- Open `Prisme-Start.exe` in the Windows ZIP to check Visual C++ and prepare the optional OpenRGB kit offline. The guide works in English and French. You can still start `Prisme.exe` directly.

## 0.8.0 (2026-12-28)

### Added

- Check Windows hardware against 297 Cooling model groups, inspect saved LibreHardwareMonitor reports and replay paired GPU or USB fan traces offline.
- Prepare a separately downloaded [OpenRGB 1.1 portable kit](docs/OPENRGB.md#prepare-the-portable-kit) with the tool and filter in the Windows ZIP.

### Changed

- Find fan settings under **Cooling**. The owner build recognizes the previous worker and scheduled task. The standard download leaves fan speeds unchanged.

## 0.7.0 (2026-12-27)

### Added

- Choose device groups for portable OpenRGB discovery and opt in to local startup.
- Use keyboard grids and separate lighting zones through OpenRGB.

### Changed

- Move eligible process sampling off the window thread.
- Explain the difference between physical and simulated tests. Use English names for guides and tools.

### Fixed

- Stop SDK output when a device layout changes.
- Use consistent memory units and accumulate partial wheel turns per control.
