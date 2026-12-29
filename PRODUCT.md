# Prisme

Prisme helps people arrange RGB devices around their workspace, sync colors with a selected monitor and design local effects. It runs on Windows. People can try the editor without hardware or an account. The Windows package includes an optional private iPhone app for the same PC.

## Interaction principles

- Start in preview. Show which outputs will change before sync. Keep source selection visible in the player.
- Let people select a device by name, inspect it in isolation and adjust its position with the mouse or keyboard.
- Keep [OpenRGB detection](docs/OPENRGB.md#use-a-local-sdk-server) separate from sync. Scanning can change lights. Permission to start the server does not select outputs.
- Distinguish a computed preview, a command accepted by software and a light someone has seen. Describe [compatibility](docs/COMPATIBILITY.md#device-support) by model, connection and evidence.
- Keep screen capture, audio and automation choices explicit. Release resources promptly when a session ends.
- Give the fans one controller at a time. Simulation leaves speeds to the existing controller. Only a [qualified worker](docs/COOLING.md#physical-control) can drive the fans. It steps aside when another controller starts.
- Approve each phone at the PC. A phone never widens its own access.
- Start in English and preserve an explicit language choice. Keep personal names and identifiers intact.

See [Design](DESIGN.md) for visual conventions, [the studio guide](docs/README.md) for tasks and [validation results](docs/validation/README.md) for observed behavior.
