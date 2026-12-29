# Prisme Mobile private pairing lab

This is a Rust test-only backend. The desktop release and existing preview cannot turn it on. No listener, Tailscale configuration, phone connection, real device status, or hardware commands are implemented here.

## Contract v1

All exchanges are JSON `POST` at `/api/mobile/v1/`, checked against the configured HTTPS host and browser Origin. Cookies are handled by the browser. The prototype ignores forwarded and identity headers. No CORS or external requests.

| Route | Body | Valid result |
| --- | --- | --- |
| `claim` | `{"invite":"<64 lowercase hexadecimal characters>"}` | `202 {version:1,state:"pending",code:"<six digits>"}` and pending cookie. |
| `confirm` | `{}` | Pending cookie: `202` until the PC owner approves. Then `200`, with the paired response and a new session cookie. |
| `status` | `{}` | Active cookie: `200 {version:1,state:"paired",source:"mock",status:{scene:1,brightness:65,paused:false}}`. |

Expired, replayed, revoked or unknown credentials return `401` (`state:"unpaired"`). Other refusals are `400`, `403`, `404` or `405` (`state:"unavailable"`). Never show a real PC as connected from sample data. Revocation is only a local owner action.

Only one device can be pending or paired. The PC issues one invitation. The phone page should remove the invitation fragment from its history before sending it; never put the invitation in a query string, logs or analytics. The invitation and pending lease each expire after two minutes. The owner types the phone's comparison code on the PC, with at most three mistakes. An approved claim trades its cookie once for a different, read-only 60-minute session. If the reply is lost, revoke locally and start over. Keep only verifiers in server memory, no persisted credentials or approval. Cookies are host-only, Secure, HttpOnly and SameSite=Strict; responses are not cacheable.

## Gates before a live trial

1. Use a dedicated **private** HTTPS hostname and restrictive tailnet access. [Cookies do not isolate ports](https://www.rfc-editor.org/rfc/rfc6265#section-8.5). Never use the hostname of the existing Agent Bridge Funnel, even on a different port. A separate host or a [Tailscale Service](https://tailscale.com/docs/features/tailscale-services) can provide its own name if permitted; a Service host needs its own tagged identity and admin authorization. Do not retag the existing PC or change its Funnel. If a dedicated hostname is unavailable, keep cookie mode off; separately review explicit, short-lived authorization kept in memory in an isolated browser origin, never an ambient shared-host cookie. The [separate token-only lab](TOKEN-LAB.md) tests that design without enabling any route.
2. Serve HTTPS on the private tailnet only, behind a maintained HTTP adapter bound to `127.0.0.1`. Verify preserved Host/Origin, bounded headers, body and timeouts, rate limits before parsing, and TLS from Safari. Never trust forwarded identities from unauthenticated clients. Do not forward MCP, the studio pipe, files, plugins, capture, macros, or fan operations. Use explicit read-only activation; stop on opt-out, revoke, studio exit, or Windows session lock. Serve no external code and do not log request bodies, cookies or invitation data.
3. Validate opt-in, refusal outside the tailnet, one-use QR, comparison, disconnect, expiry, revocation, browser refresh, duplicate/malformed messages, oversized catalogues and the unchanged Agent Bridge endpoint. No live lighting writes under this approval.

## Verify on Windows

```powershell
cargo test --offline --locked --bin prisme mobile_pairing
```

Three focused tests cover the actual Windows random/hash API and the in-process request boundary. They do not establish behavior over a real Serve/Safari connection.
