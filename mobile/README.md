# mobile: the phone app

A private web app that the PC serves to paired iPhones over Tailscale. No build step, no package, no outside script. Windows embeds these files when it compiles, so rebuild Prisme to see a change on a phone. A new file also needs its route in `src/mobile_trust/server.rs`.

## Files

| File | Job |
| --- | --- |
| `app.html`, `app.css` | Page shell and styles |
| `app.mjs` | State, gestures and the content of the five tabs: studio, effects, devices, system, settings |
| `app-profiles.mjs` | Saved profiles: list, sheets that name, replace or remove one, auto play |
| `app-rules.mjs` | Automations: layers, their rules, the rule editor and its steps |
| `app-curves.mjs` | Fan curves: the editor under the finger, and the speed each output would take |
| `app-frame.mjs` | Fixed markup of every screen: titles, buttons and notes. `app.mjs` fills the rest |
| `app-usage.mjs` | The Monitor tab, then who is using the PC: one measure, one application, one process |
| `app-kit.mjs` | Language, escaped text, icons and animated previews |
| `app-link.mjs` | Pairing, passkey sign-in, session and every call to the PC |
| `scan-invitation.mjs`, `vendor/qr-decoder.mjs` | Camera and QR reading |
| `manifest.webmanifest`, `*.png`, `prisme.svg` | Icons and home screen name |

Earlier pages, still served by the other modes and the labs: `trust-client.mjs` and `studio-remote.mjs` (private preview), `index.html`, `preview.*`, `light.mjs` (supervised pilot). `pairing*` and `contract/` are a browser rehearsal that no build serves: open it with `python -m http.server 48761 --bind 127.0.0.1 --directory mobile`.

## One tap, end to end

1. `app.mjs` builds a typed action. `app-link.mjs` sends it to `lights` (brightness, power) or `lights/app` (everything else).
2. `src/mobile_trust/router.rs` checks the origin, then `router/lights.rs` and `router/app.rs` check the session and what this phone may do.
3. The window thread picks it up in `src/ui/trust_settings/lights.rs` or `trust_settings/app.rs` and applies it like a click in Prisme.
4. The answer carries the new state. A busy PC answers 409 and the app tries again for a few seconds.

To add an action, change these together: the markup of the control in `app.mjs`, or in `app-frame.mjs` when it is always on the page, its gesture in `DO` (`app.mjs`), the type and its right in `router/app.rs`, its effect in `trust_settings/app.rs`, the simulated PC in `tools/tests/mobile/mobile-app-fixture.mjs`, then the test.

## Try it

- **No PC, no hardware:** `node --test tools/tests/mobile/mobile-app.test.mjs` runs the app in WebKit against the simulated PC. It needs Playwright.
- **Real answers from Rust:** the two `mobile-trust-*.e2e.mjs` runs described in [tools/tests](../tools/tests/README.md).
- **Real phone:** for the person only, with [Connect an iPhone](REMOTE-TRUST.md#connect-an-iphone). It uses the installed Prisme and the real list of phones. Pairing and approval always happen on the unlocked PC.

## Limits that must hold

- A phone never approves a phone, never widens its own rights and never revokes itself. When it pairs again, its old key goes only after the PC approved the new one and the phone signed in with it.
- Calibration stays on the PC. Profiles, rules, layers and fan curves are edited from any phone approved for lighting, never from a read-only one. Profile files stay on the PC, and so do combining, importing and exporting layers.
- No screen image and no sound leaves the PC.
- The list of applications is read only. No command line and no window title leaves the PC, and the phone stores nothing of it.
- Codes, invitations and session proofs never go into a stored file, a log or an address sent to a server.

## Other guides

- [REMOTE-TRUST.md](REMOTE-TRUST.md): access, protocol, storage and what each test proves.
- [REMOTE.md](REMOTE.md), [pairing/](pairing/README.md), [contract/](contract/README.md): earlier pilots, kept for reference.
