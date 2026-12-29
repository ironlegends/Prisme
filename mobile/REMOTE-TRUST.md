# Trusted phones on Windows

The Windows package includes two iPhone launch modes. A normal launch leaves the listener closed, unless `iphone-origin.txt` sits next to the executable. The supervised mobile pilot, manual loopback modes and disposable labs remain separate.

## Connect an iPhone

Use the [Windows package](../docs/BUILD.md#windows-zip). The private relay requires the verified Windows Tailscale 1.106.4 installation, private HTTPS, one to four untagged iPhone or iPad devices of the owner, and an effective rule admitting only those devices on TCP 10443. An unrecognized CLI build, ambiguous identity, Funnel or a conflicting route blocks setup. Prisme leaves the network policy unchanged.

1. Connect the iPhone to Tailscale. Quit any earlier Prisme instance from the tray. Start `Prisme.exe --iphone`. Leave Windows unlocked with **Trusted phones** open.
2. Choose **Arm locally**. Wait for the private access check. Choose the read-only invitation or the lighting preview invitation. An invitation lasts up to two minutes.
3. Use Camera on the iPhone for the first QR. Open the private page in Safari. Choose **Add approved phone** there and scan the second QR in the page. If the camera is unavailable, enter the invitation from the PC in the page. Keep both codes private.
4. Enter the six digits from the iPhone on the PC. Choose **Compare**. Complete the passkey prompt on the phone. Verify the requested access on the PC and approve that phone. Cancel if you do not recognize the request.
5. To reconnect, arm the same mode again. With an approved phone and no invitation, the single QR opens the private page. Sign in with the passkey. Reloading can resume a pending enrollment. A new session still needs verification.

The preview can optionally use one supported, already initialized USB lighting zone with separate local consent. Select the approved phone and zone on the PC. The alternative `Prisme.exe --iphone-studio` uses a separate registry, in-memory Studio editing with outputs off and an optional local grant to read sensors. That mode never changes fan speeds. `--iphone` can, only with an existing [qualified cooling worker](../docs/COOLING.md#physical-control). The two modes require separate enrollment.

Choose **Stop** or leave the page to close the temporary route. In the read-only and preview modes, Windows lock blocks access. Lighting access in the phone app keeps working, see below. An unconfirmed shutdown blocks rearming. Check the local Serve state before retrying Stop. To withdraw authorization, choose **Revoke selected phone** and confirm the selected phone.

## The phone app

With `--iphone`, or a normal start when `iphone-origin.txt` sits next to the executable, the private page is the full app (`app.html`, `app.css` and the seven `app*.mjs` files). Its five tabs cover the studio, effects, devices, system and settings pages. It controls this PC only: screen, sound and GPU effects use the PC's own sources, and no screen image or sound leaves the PC.

- Two routes carry everything: `lights` for brightness and power, `lights/app` for the 26 typed actions in `router/app.rs`. Both share one queue read by the Windows UI thread, so a phone gesture follows the same checks as a click in Prisme and two open phones take turns. A desktop that stays busy for a second answers 409 and the app sends the gesture again for a few seconds.
- A phone approved for lighting can start, pause and stop outputs, choose any effect, apply a profile, create, rename, replace or remove one, start auto play, edit rules and layers, run them for the session, change fan modes and redraw the three fan curves. The cooling engine keeps its own limits, its 80 °C fallback and its single owner. A curve is sent whole and checked like one drawn on the PC: same number of points, never falling, no lower than the minimum of its group, and 100% at 80 °C. Calibration stays on the PC. An edit names the profile, rule, layer or curve as the phone last read it: if the PC changed it since, nothing is written and the app reads the list again. Any rule edit turns automations off, as on the PC.
- Zones of one controller form one device, with a chip for each zone. The Govee light follows the effect while a sync runs and is set on its own otherwise. Lights started from a phone survive screen sleep, wake, lock and display changes, and [light rules](../docs/MACROS.md#triggers-and-limits) keep running with them. Lights started in the window of the PC still stop there.
- PC readings run while the app is open on any tab and stop 8 seconds after its last request.
- A read-only phone sees the same pages for 90 seconds, with every control disabled. Read-only access ends 30 days after approval. Lighting access has no end date.
- A phone approved for lighting stays signed in on that browser, for up to 400 days. It still answers while Windows is locked or the screen is off: brightness, outputs and fans respond, screen and sound wait for the unlock. To end its access, revoke the phone on the PC or from another phone.
- **Pair this phone again**, from an open session with a lighting invitation, replaces this phone's own key. The old key works until the PC approves the new one and the phone signs in with it. Every other approved key stays excluded, so a phone cannot be added twice. If Prisme restarts between the approval and that sign-in, both keys stay listed: revoke the old one on the PC.
- A phone can revoke another phone, never itself. Cross-check on the PC in **Trusted phones**.

`node --test tools/tests/mobile/mobile-app.test.mjs` runs the app in WebKit against a simulated PC. `python -X utf8 tools/tests/run_all.py phone lab` runs it, then the checks against a real server described below, which cover the earlier page. Both need Playwright and touch no hardware.

## Access lifetime

This table describes read-only and preview access. Lighting access in the phone app differs: it stays signed in, and neither a reload nor a Windows lock ends it.

| Moment | Expected behavior |
| --- | --- |
| Enroll | Owner present at Prisme. Create a read or preview-edit invitation in Settings, then compare the six digits from the same phone. After the phone registers a passkey, approve the exact candidate and scope on the PC. The invitation and transient proofs are not the grant. |
| Open away from home | On a deliberately armed, awake and unlocked PC, only a previously approved credential can start a new short session. Use a fresh single-use WebAuthn ceremony, exact private HTTPS origin and user verification. An opaque grant selector may stay on the phone for reconnect; it grants nothing by itself. Safari keeps the short bearer only in memory. The credential may ask for passcode rather than Face ID and may sync; it does not establish a physical iPhone's identity. An independent owner-approved Tailscale rule for the exact peer is still required. |
| Reload, close tab, disconnect | Loss of the browser proof ends access on that tab; reauthenticate against the same grant, not a new local decision. Explicit **Disconnect** invalidates the app session and a pending sign-in. Browser/network loss alone is not a server revocation witness; the 90-second session still expires. |
| Stop or Windows lock | Stop invalidates the Windows guard first, then clears sessions and invitations, closes and joins this listener, and resets the preview. A Windows lock or output epoch change also rejects reads and commits; a fresh local arm is required. The PC can be on and locked: this interactive mode does not serve it. Sleep/hibernation suspend execution and shutdown removes it; this never wakes or unlocks Windows. |
| Revoke | Local **Revoke selected phone** invalidates that grant and any in-flight operation checked at commit; other grants stay distinct. Success requires persisted removal (no false success if disk fails). A storage error disarms the process, and recovery must confirm persisted state before re-arming. Tailnet rule removal is a separate connectivity control, not a promise to close an already delivered request. |

## Protocol and boundaries

- The base grant is `studio:read`. Optional rights include `lighting:edit`, `devices:brightness` and `metrics:read`. The PC controls additional grants. Lab callbacks stay inert. Outside the phone app above, a phone cannot start hardware or select a new capture source. No phone can manage files or run commands.
- Passkeys use the official `webauthn-rs` verifier with exact RP hostname and full origin, user verification required and no experimental exceptions. Challenges are capped at 60 seconds, kept in memory and consumed when answered. Lease proofs last at most 90 seconds and are bound to the current host/grant, local epoch and session; queued grants are rechecked at application. No refresh token. Do not persist proofs or put them in URLs, or enable verbose provider logging.
- Windows user DPAPI plus Prisme's safe writer store only public credentials, owner-chosen rights and, for lighting access, a fingerprint of each signed-in browser, with one exclusive lock, capacity eight, and 30 days for each read-only enrollment. No automatic trust migration or backup replay; the sealed local registry is not exported or part of a Studio look. After expiry, changed host origin, device replacement or permanent revocation, presence on the PC is required again.
- The listener binds only to an ephemeral IPv4 loopback port. With either iPhone flag, [Tailscale Serve](https://tailscale.com/docs/reference/tailscale-cli/serve) provides a temporary private HTTPS route while the PC panel is armed. Prisme verifies the effective policy and destination before serving requests and periodically while active. The explicit origin flags below still use manual loopback. No route is installed at startup without `iphone-origin.txt`. Prisme ignores forwarded identity headers and requires application authentication.

## What could work while Windows is locked?

The phone app already answers while Windows is locked, as long as the session stays open with Prisme running. This older note is about an engine that would need no session at all.

A later opt-in, noninteractive engine could offer only known public lighting state/presets and specifically approved metrics while the PC is awake, with separate owner-configured startup, scopes and compatible output drivers. It must not capture the desktop, send synthetic input, run remote commands, bypass the lock, or reuse the interactive Studio's private state. It needs its own lifecycle and rollback qualification. Sleep/hibernation and shutdown still cannot be served by the machine. This engine does not exist in the candidate.

Before activating a real adapter: review the dependency graph and storage/mutation contract, qualify TLS/Host/Origin, private peer ACL, actual Windows lock/Stop/restart, and Safari WebAuthn (including cancellation and revocation) with no LEDs or fans connected. Require new operator approval for a permanent route, live test or service.

### Browser-to-Studio witness

The single browser runner launches the same trusted preview owner and HTTP worker as the app, without starting Studio. Its disposable Chromium and Windows WebKit paths check the two scopes, a confirmed edit and readback, stale scene refusal, disconnect/reload, selective revocation and Stop. The separate native test below retains the interrupted-stop and disk/restart witnesses rather than duplicating them in a legacy browser service.

```powershell
cargo test --locked --offline --features mobile-trust-router,mobile-trust-panel-lab --no-run
node tools/tests/mobile/mobile-trust-wire.e2e.mjs <test-exe-from-cargo-output> <sha256> --product
```

Chrome pins the disposable certificate's key; the independent GET verifies the exact CA and SNI. Windows WebKit uses a test signer, not a physical authenticator. Setting `PRISME_TRUST_NATIVE_ARM=1` uses the actual Windows display/desktop check and the app's owner Arm entry point instead of synthetic time. This pass requires an awake unlocked desktop; run the standard suite separately to check expiry with its injected monotonic clock.

### Inert Studio authorization and local recovery slice

`mobile-trust-preview-lab` exercises a single brightness action through the existing `Control` and `Job::run` on the real `Runtime` with no devices or private source, without opening a listener or launching the desktop UI. The read-only lease never gets a render permit. A lighting lease has one revocable permit bound to its epoch and bounded by both the monotonic session and the absolute grant date. Dropping that lease (rotate, leave, Stop, revoke or storage fault) invalidates outstanding work. A completion consumes only its own channel, then requires the current grant and the same permit before exposing its snapshot. The device-free fixture publishes the real Studio `View` before replying; its synthetic epoch does not prove Windows lock/resume, a visible Studio window or hardware output.

Local recovery finishes the exact recorded UUID only when the marker and sealed registry agree, verifies the replacement while still under the vault lock, and then removes the marker. A mismatched, absent or unreadable grant cannot be treated as already revoked. A separate explicit **Reset all** is the conservative choice for an ambiguous ordinary marker; an unreadable-at-file-level, oversized or redirected marker remains blocked. An I/O failure retains the hold instead of claiming success. The next open is disarmed, with no restored sessions. The admission marker below covers an incomplete run and refuses access if the first mark cannot be stored.

A separate no-listener case shares the pilot's Windows desktop guard between local trust and its native preview permit. A reported loss prevents a queued command even if the same epoch returns; Stop ends the same guard, and a terminated guard cannot be armed again. Desktop readings are simulated in this case. It does not attach trust to the real Settings window, reopen a socket, or prove a Windows lock/resume.

### Off-screen owner panel

The opt-in `mobile-trust-panel-lab` is excluded from the app. The visual witness uses actual Win32 widgets and the same sheet painters as Settings in a hidden window, with no Studio startup, published View, socket, physical device or real iPhone. The controller remains the same pairing/approval and DPAPI registry; no app mode exposes this panel. Reading and permission for one preview path are separate choices. Compare precedes approval of the exact candidate and scope; exhausted invitations can be cancelled without disconnecting other authorized phones.

Displayed selections and confirmation target the same device ID, not a list position. A Stop with unconfirmed teardown invalidates authorization before showing the blocked state. Failed revocation is not acknowledged: the panel hides Arm, offers only eligible local recovery, keeps different devices distinct, and reopens disarmed. The visual witness checks bounds, masked and cleared code, button rendering and stale actions. The joined witness uses the same owner projection and controller, two software passkeys over an ephemeral IPv4 loopback, and one exact 100-to-42 brightness change on the device-free Rust engine. It reads the published Studio view independently of the edit receipt, denies writes with read-only authority, and verifies an injected Stop failure, real disposable-registry write failure, selective recovery, and actual socket closure. This is not a TLS/Safari, Windows lock, or permanent route witness and does not prove safety if the first durable marker cannot be written.

On Windows, run the two isolated witnesses explicitly:
```powershell
cargo test --locked --offline --features mobile-trust-panel-lab native_owner_actions_match_the_rendered_candidate_and_recovery_state -- --ignored
cargo test --locked --offline --features mobile-trust-panel-lab owner_loopback_reaches_inert_studio_and_denies_after_failed_stop_or_save -- --ignored
```

### Durable admission marker (local lab)

A new run creates and flushes a separate exclusive marker under the existing vault lock **before** an Arm, bind, or offline revocation. Failure leaves the owner off and no listener is opened. A clean Stop cuts authority first; only the matching listener's confirmed shutdown lets it remove a healthy run marker. One missed check does not settle it: Prisme rereads the route for up to four seconds and retries the marker for one second. A storage fault keeps the old vault locked until the listener joins and keeps the marker even then.

A crash, a power cut or an inconclusive Stop leaves the marker. The next start picks that run up only if the vault lock is free, the marker is whole, no revocation is pending, the sealed registry opens and the lock file still says that every save succeeded. Prisme writes that word before the marker and withdraws it at the first failed save, through the handle that it already holds. The run reopens disarmed, with the phones on disk and no session in memory. As at every start, nothing is served until Serve, Funnel and the Windows socket table show no trace of an earlier route. Otherwise the access stays closed and **Trusted phones** shows the reason. With `iphone-origin.txt`, Prisme tries again every 12 seconds. A failed save, an unfinished revocation, a damaged registry or a marker from an earlier version still blocks the run.

After a cold block, local recovery can finish only an exact stored revocation UUID backed by the sealed registry. With no verifiable intent, the separate, explicit Remove all option confirms a re-read empty registry. Recovery removes the intent before the run marker and reopens disarmed; a new Arm is still required.

The witnesses inject a real first-create failure in a disposable vault, lose the revocation journal write, and separately verify an ordinary loopback shutdown, stale closure refusal and targeted recovery after a real save refusal. A run dropped without a Stop reopens with the same phones, and each doubt above keeps it closed. They do not simulate a power cut. The contract assumes a local, unmodified filesystem and storage stack that honors the requested flush and the required ordering/durability of metadata, including file creation and replacement. It makes no guarantee about lost, altered, restored or failing storage.

Next: keep the lab out of the app and connect the owner controls only to the authorized private adapter without migrating trust from this lab. Real Windows lock/resume, private routing and Safari still require dedicated verification and new consent.

### Typed public preview controls (trust lab)

The trusted fixture now sends the same bounded Rust preview commands instead of a fixed brightness value: brightness, pause/resume, play a public effect, previous/next/random from the real public history, and effect-bound speed, RGB slots, orientation and native palettes. The readback is projected from the renderer before acknowledgement; it contains no device inventory, capture source or telemetry. A stale effect edit returns a conflict, and a read-only grant or lost lease still cannot change anything. Device brightness, telemetry, power and physical outputs are outside this scope; no product UI is activated from this lab.

The public SignalRGB interface is a comparison, not an authenticated Pro or device-parity claim. Native sliders, RGB slots, orientation and named palettes have counterparts. Prisme lacks arbitrary option/list editors, sensor bindings, text fields, supplier colour menus, an account and multi-PC discovery. The supervised path's mapped-device brightness and aggregate monitoring remain distinct from this fixture. Without an authorized Pro session, the public client does not verify account/entitlement flows, an actual fleet's discovery and reconnect, vendor-device feedback, effect-specific option values in use or provider catalogue parity. See [SignalRGB release notes](https://docs.signalrgb.com/changelogs/#2580) and the [public remote client](https://remote.signalrgb.com/).

### Synthetic private HTTPS preflight

`node tools/tests/mobile/mobile-trust-wire.e2e.mjs <test-exe> <sha256> --serve-preflight` checks synthetic [ServeConfig](https://github.com/tailscale/tailscale/blob/main/ipn/serve.go) snapshots before the Rust fixture is spawned. It requires the exact private authority, HTTPS port and IPv4 loopback proxy, canonical TCP keys, and no Funnel on that port. The same fixture has a GET-only mode, with no browser or Tailscale executable. Full browser mode also checks the synthetic snapshot and uses the same worker for TLS, owner actions and typed updates. Neither mode nor proxy identity headers prove live peer authorization, ACL, DNS, Serve state or Safari compatibility.

### Offline public presentation

The mobile Studio view also accepts an explicit isolated presentation mode, read-only by default. It reuses the existing controls, catalogue search/pager and native effect sheet rather than creating a second UI. It is not mounted by the normal or supervised app; the lab feeds only the public snapshot and catalogue. No hardware/device controls, metrics, credentials, account or output are exposed. An optional named adapter can adjust only the current public preview speed with explicit scope, a supported native parameter and a callback; without both it remains read-only. Local Tide and Solid snapshots demonstrate that the sheet shows only supported options and the read-only labels remain true, including if a caller offers the wrong mode.

On Windows, no listener is required for the isolated Chromium witness. Build the test binary with `mobile-studio-remote` only (no WebAuthn feature) and use its exact SHA-256. The browser intercepts the same local assets and applies the Studio styling marker without the pilot marker or transport script. One disposable Rust process computes the same catalogue pages and in-memory state over bounded stdin. The optional lab action forwards only Tide speed through the existing typed Control/Permit, displays a fresh readback, and rejects a stale action after the owner revokes. It is not a WebAuthn grant or a running service.

```powershell
cargo test --locked --offline --features mobile-studio-remote --no-run
node tools/tests/mobile/mobile-trust-presentation.e2e.mjs <test-exe-from-cargo-output> <sha256>
```

This tests the product view and the data contract, not deployed trust, a physical device, private network identity, SignalRGB Pro, Safari or the actual iPhone. The trust protocol remains a separate disabled lab. Before enabling it in any app, verify the real owner session, lock/Stop, revocation and storage contracts under an authorized deployment, measure the established WebAuthn verifier's isolated cost, and keep the ordinary build unchanged.

### Experimental local Settings

The separate `mobile-trust-experimental` build accepts `--mobile-trust-settings <exact-private-origin>`. Merely compiling or opting into the setting neither opens a trust store nor starts a service. Opening **Trusted phones** in Settings opens only the owner registry for that exact origin, in the existing Windows profile, and the panel remains disarmed. The owner can review entries, revoke the exact selected device, or recover an interrupted transaction. Revocation verifies the sealed replacement before clearing the journal. The product panel refuses a reset if it cannot read a sealed registry for the configured origin. Returning from Settings releases the registry lock. Nothing from the lab profile is migrated.

The panel only manages the local registry. It never admits a browser, opens a listen port, grants permissions, starts an enrollment, or makes a trust-controlled runtime command available. The ordinary Windows Studio still starts as usual (including its existing device detection); validation did not launch that executable. The lab's WebAuthn session, TLS relay, virtual passkey and test host are not linked into this mode. The established verifier library supplies the saved credential type; the opt-in does not include the mobile transport.

### Experimental trusted preview

The `mobile-trust-router` build adds **Arm locally** to the existing experimental **Trusted phones** Settings page. Configuring the origin and opening the page still leaves it off. Only the rendered owner control can start one new generation with a live Windows guard. A durable journal precedes binding; Stop or leaving the page releases the listener before clearing the journal. An uncertain close or failed save leaves recovery required. No HTTP endpoint arms, approves or recovers a grant. The ordinary application and management-only feature do not gain a running listener.

The dispatcher implements the owner-approved registration sequence, WebAuthn sign-in, bounded public preview state/catalogue, disconnect, and typed preview edits under the short lease. The grant, desktop and generation are checked separately from transport. The renderer has no Studio, capture, device or telemetry handle. The mobile page distinguishes read-only and preview edit, keeps the bearer only in memory, and uses the same CSS and effect sheet without exposing hardware controls.

The Windows tests use the product owner store, loopback listener, exact-origin route and disposable passkeys. Neither the TLS/browser fixture nor its native Arm pass proves physical iPhone or locked/sleep-transition behavior, effective Tailscale ACLs, physical output or a permanent mapping. No real profile or network setting is changed.

Use a separate, exclusive generation for a future trusted mount, not a second authority on an active supervised pilot. Stop must detach and join that generation: disarming invalidates leases first, but an outstanding router reference can hold the vault lock until it is dropped.

The Windows HTTP witness uses the existing Hyper listener on an ephemeral IPv4 loopback port. It delays a valid bounded POST body after closing the synthetic desktop guard, reads the refusal, then joins the listener and checks the port no longer accepts a connection. It does not arm trust, use the real vault, or exercise TLS or a private network route.

Trusted preview changes now target a separate public-only render state, not the Studio's View, Control, or capture worker. The state accepts only a public catalogue scene and typed preview edits, with no Start, private source, device, or telemetry capability. It renders a small thumbnail from the existing native draw function on demand and caches it until the visible settings change; this is not a continuous animation or a reproduced physical output. The permit covers the mutation and the route rechecks the same lease before returning the result. The in-memory test proves denied read-only/private-scene changes and reads back a real dimmed Solid pixel without accessing the desktop.
