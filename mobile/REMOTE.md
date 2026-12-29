# Prisme Mobile Remote

The Rust Studio owns lighting state. The browser sends a closed set of commands and displays the state returned **after** the engine applies them. It never starts discovery, a device connection, synchronization, camera, microphone, a private source, or a fan. Only the PC can start lighting output. Mobile can dim/tune an already synchronized, mapped zone; unknown devices and direct SDK outputs without a known mapping are not adjustable. The PC must be ready before the pilot opens its loopback socket. A lost desktop or Stop ends that admission, including jobs not yet admitted at the renderer; returning to the same desktop does not re-arm it.

This is a supervised pilot, not a durable remote: one invitation, a four-minute host window and at most 90 seconds of access. See [the proposed trusted-phone design](REMOTE-TRUST.md) for a separate follow-up.

## Private access

- The separate `mobile-studio-remote` build has no listener until the local operator uses `--mobile-remote` with the exact private HTTPS origin and starts it in Prisme. It cannot start a second material Studio beside the ordinary instance in the same Windows session. The inert read-only pilot remains separate.
- Scan the one-use invitation in Safari and compare its six digits at the PC. The PC chooses **Read only** or **Lighting + PC status**. Different in-memory proofs make a read token incapable of applying lighting. No account service, saved key, or automatic reconnection.
- Expose this listener on the tailnet only via the expected private Tailscale Serve route. Rust listens on IPv4 loopback. No Funnel/public tunnel. Lock, expiry, stop, local revocation or explicit Disconnect cut off commands; leaving Safari clears the browser's copies. A request already delivered cannot be recalled. The finite session and Serve cleanup guard remain even though no countdown is displayed.
- Pausing freezes the animated effect; it does not resume outputs stopped on the PC. Turning off lighting sets its level to zero, not the computer's power. Changing a look does not save a preset or edit files.

## Screens and compatibility

- **PC and connection:** one explicitly approved PC, read/control state, explicit refresh and disconnect.
- **Effects:** the real public Prisme catalogue, server-side search, back/forward through the current Studio's in-memory public-effect history, shuffle, play and edit. Its static thumbnails come from the same renderer as the desktop gallery, never desktop pixels. The PC can decline busy or private changes; choosing a public effect never exposes the previous private content.
- **Parameters and devices:** confirmed intensity, pause/resume and per-mapped-device brightness. Each effect exposes only its native speed, colors, palettes and orientation. FPS appears only when measured by Studio. There is no generic parameter or shell route.
- **Monitoring:** read-only CPU, memory, disk/network rates and locally available sensor scalars. A single request measures rates over a short interval; unavailable values stay blank, and nothing polls in the background.

This is a native Prisme implementation, informed by the [SignalRGB Mobile Remote](https://remote.signalrgb.com/) and [official release notes](https://docs.signalrgb.com/changelogs/), not a copy of the client. SignalRGB's vendor-specific effect text, choice lists, sensors and effect packages, cloud account and multi-PC discovery are not supplied by this contract. No hardware model, actual iPhone, or external route is qualified by offline tests. To reproduce the inert native HTTP run on an unlocked Windows test desktop:

```powershell
cargo test --locked --offline --features mobile-studio-pilot,mobile-studio-remote mobile_studio::tests::remote_studio_loopback_receipt -- --ignored --nocapture --test-threads=1
```
