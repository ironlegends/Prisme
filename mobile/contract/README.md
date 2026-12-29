# Phone preview v1

Earlier pilot, kept for reference. The table and the gates below predate the [current app](../README.md).

[The module](index.mjs) is an in-memory fixture, not a wire protocol. Start with `demo`; call `preview(state, change)` and render the result. An invalid change returns the original object. The fixture never pairs, listens, persists, or contacts the PC. Run `node --test mobile/contract/test.mjs` from the repository root.

| Feature | Phone preview | Windows studio today |
| --- | --- | --- |
| Lighting | Eight sample effects, integer brightness 0–100, animation pause/resume | Local API: status, built-in effects, scene with optional level, brightness, solid color and pause. Resume is PC-only. |
| Presets | Three examples. Pass just `{scene, brightness}` together. | No saved user presets exposed through the API. |
| Pairing | Blocked. Never show “connected”. | No phone transport. |
| Layouts, monitoring, macros, LCD | Blocked | [Local features only](../../docs/COMPATIBILITY.md). No API access. |
| Cooling | Blocked | [Readings and simulation](../../docs/COOLING.md), no fan commands. |

[Public scene IDs](../../src/studio.rs) are sparse. A null status scene means the source is not public. Neither scene selection nor the pause flag proves device output. The [Windows pipe](../../src/local_api.rs) rejects remote clients and requires the same account and session. The [six stdio MCP tools](../../src/local_api/mcp/tools.rs) require that pipe. Neither interface is a phone endpoint.

## Gates for a future private connection (not implemented)

1. Default off. Owner opts in on the PC separately from Local API. Require an authenticated encrypted connection restricted to the selected private network. Never forward pipes, MCP, command strings or files.
2. Pair one device at a time via a one-use, short-lived invitation separate from the navigation QR. Verify a matching code and approve the device on the PC. Count only confirmed, live sessions. Expire failed or disconnected sessions; support immediate per-device revocation. End access on opt-out or studio exit.
3. Begin read-only: public status and paged effects only (at most 40 per page). Bind each session to its approved scope. A separate lighting grant may allow only a listed scene and/or integer brightness, validated again by the PC. Keep [studio refusal rules](../../src/ui/workbench.rs); no wake, capture, device activation, or delayed replay. Re-read after a timeout rather than retrying a change.
4. Before enabling a live build, test failed/expired pairing, reconnect, revocation, oversized catalogues, stale requests and safe defaults on a real phone. Keep demo and live state separate. Never replay demo choices.

[SignalRGB's public changelog](https://docs.signalrgb.com/changelogs/) documents a browser remote, QR pairing and connected-phone counts. It does not establish which desktop tools are available on the phone. The [separate lab](../pairing/SERVE-PILOT.md) opens in a browser, has a local owner switch and a private navigation QR. Its terminal counts valid sample grants (0 or 1), not online phones. No desktop Settings toggle, live control or Safari qualification yet. The sample controls are Prisme's own scope, not verified feature or visual parity.
