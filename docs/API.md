# Commands and local API

Prisme writes UTF-8 JSON to standard output. Use a pipeline in PowerShell 7 so it waits for this Windows GUI program. Commands fail with a nonzero exit code and a JSON `error`.

## Offline commands

These examples assume you are in the repository after a [release build](BUILD.md). You can also point `$exe` at a portable executable.

```powershell
$exe = Resolve-Path .\target\release\prisme.exe
& $exe --version | ConvertFrom-Json
& $exe --help | ConvertFrom-Json
(& $exe --list-effects | ConvertFrom-Json).effects
& $exe --check-effect (Resolve-Path .\examples\Dawn.prisme-fx.json) | ConvertFrom-Json
& $exe --check-pack .\examples\packs\Fjord.prisme-pack.json | ConvertFrom-Json
```

Effect validation takes an absolute local path. [Pack validation and extraction](PACKS.md) also accept normal relative paths. The catalogue lists generated scenes in English. No running instance or API permission is required.

| Command | Effect |
| --- | --- |
| `--cooling-catalog` | List [Cooling model groups](COOLING.md#check-device-compatibility) and their source data offline. |
| `--check-cooling` or `--check-cooling --lhm` | Read Windows identities or inspect a saved LibreHardwareMonitor JSON tree on standard input. |
| `--inspect-signalrgb` or `--inspect-fan-profiles` | Report what can be read without saving. |
| `--inspect-file-sensor PATH` | Preview the first Celsius value in an explicitly chosen local `.sensor` file, without importing it. |
| `--import-signalrgb` or `--import-fan-profiles` | Update Prisme’s private working copy. Close Prisme first. |
| `--use-live-signalrgb` | Remove the SignalRGB working copy and return to active settings. Named copies stay available. |
| `--export-profile` | Print a limited layout backup. Treat the output as private. |
| `--verify-profile` | Validate `profile.json` next to the executable and count zones, samples and light segments. |
| `--measure N` | Measure the current desktop pipeline for 1–600 seconds without device output. |
| `--synthetic N` | Measure with generated input for the same duration range. |

A sensor file holds one Celsius value on its first line. This preview accepts an absolute path on a fixed local drive, a file of up to 256 bytes, and a UTF-8 first line with a value from −273.15 to 150 °C (a decimal point if needed). It returns `temperature_c: null` if the file is unavailable, invalid, busy, future-dated or more than three seconds old. This checks the file’s modification time only. It does not open paths from an imported profile, save preferences, start monitoring or control a fan.

The original French flags remain available. `--openrgb` queries a local SDK server. `--openrgb --capabilities` reports each server ID, device type, mode count, active mode index, eligible Direct index or `null`, zone count and LED count. Indices start at zero. This read-only query omits names, serials and locations. A Direct index alone does not authorize output. `--diagnostic` can also discover a configured light on the LAN and report attached hardware. See [Data and privacy](PRIVACY.md).

## Control a running session

In **Settings**, enable **Local API**. Other processes under the same account in this Windows session can control the scene until you disable it or exit. Test in local preview first. Changes affect already active outputs.

```powershell
& $exe --api status | ConvertFrom-Json
& $exe --api scene "Northern lights" | ConvertFrom-Json
& $exe --api brightness 55 | ConvertFrom-Json
& $exe --api effects 0 10 | ConvertFrom-Json
& $exe --api color 01C3AD 38 | ConvertFrom-Json
```

| Operation | Behavior |
| --- | --- |
| `status` | Return the scene, brightness and pause state. A source outside the allowed list has a null scene. |
| `status-lite` | Return only `ok`, `scene` as a public integer ID or null, `brightness` and `paused`. |
| `scenes` | List the allowed IDs and their original v1 French names. IDs have gaps. |
| `effects OFFSET COUNT` | Return 1–40 entries with English names. Start at offset 0 and use the returned `next` offset until it is null. Offsets refer to the filtered list. |
| `scene NAME [LEVEL]` or `scene ID [LEVEL]` | Select a listed effect. English and French names are case insensitive. Preserve accents. Optional brightness applies with the selection. |
| `brightness N` | Set an integer percentage from 0 to 100. |
| `color RRGGBB [LEVEL]` | Select a solid color and clear the current layers. Optional brightness applies with the selection. Rendering, painting and calibration still apply. |
| `pause` | Stop capture and output. Repeating the command leaves the session paused. Resume in the UI. |

Levels are integer percentages from 0 to 100. A combined scene or color change validates both arguments before dispatching one command. It also stops automatic profile playback. No command starts output, enables a device, selects capture or changes fan speeds. If a response times out, check the state before retrying.

## Optional local MCP bridge

Start Prisme yourself and enable **Local API** for this session. Configure a trusted MCP client to run your local `prisme.exe` with the single argument `--mcp` over standard input and output. Keep confirmation enabled for lighting changes. The client launches a separate bridge process. It opens no listening socket, starts no studio and grants no API permission. Disable **Local API** to revoke access while the bridge is running.

The bridge implements the MCP **2025-11-25** [lifecycle](https://modelcontextprotocol.io/specification/2025-11-25/basic/lifecycle), [stdio transport](https://modelcontextprotocol.io/specification/2025-11-25/basic/transports) and [tools](https://modelcontextprotocol.io/specification/2025-11-25/server/tools). It offers no resources, prompts, file operations or remote transport. Tool discovery works before you enable the API. Every tool invocation, including the catalogue, needs a successful request to the session's named pipe.

| Tool | Arguments | Result |
| --- | --- | --- |
| `prisme_status` | None | Public effect ID or null, brightness and pause state |
| `prisme_effects` | Optional `offset` (default 0) and `limit` (default 20, maximum 40) | `effects` with built-in English names and integer indices, plus `next` |
| `prisme_scene` | Numeric `index` from the catalogue, optional `brightness` | Updated status |
| `prisme_color` | Six hexadecimal digits in `hex`, optional `brightness` | Updated status |
| `prisme_brightness` | Integer `brightness` from 0 to 100 | Updated status |
| `prisme_pause` | None | Paused status |

The bridge rebuilds tool results from known fields. It never forwards raw pipe messages, internal errors, sensor values, paths, saved names or device data. It cannot resume a paused session. The studio can refuse changes, for example while editing, switching scenes or using audio input.

### Client sequence

Send one UTF-8 JSON object per line. Wait for the `initialize` result, verify the negotiated version, then send `notifications/initialized`. Wait for each response before issuing a dependent call. The example shows client messages only.

```jsonl
{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25","clientInfo":{"name":"example","version":"1"},"capabilities":{}}}
{"jsonrpc":"2.0","method":"notifications/initialized"}
{"jsonrpc":"2.0","id":2,"method":"tools/list"}
{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"prisme_status","arguments":{}}}
```

* Use LF or CRLF and keep the payload below 65,536 bytes per line. Duplicate keys, malformed UTF-8 and incomplete lines are rejected. Batches are unsupported. Use a fresh integer or string ID of at most 128 UTF-8 bytes. Reconnect after 8,192 request IDs.
* `ping` returns an empty object after initialization starts. Notifications never execute tools. Unknown methods or tools produce JSON-RPC errors. Invalid tool arguments or a failed local request return a tool result with `isError: true`. Successful calls include the same data in `structuredContent` and JSON text.
* Requests execute in input order. The input queue holds up to 16 messages and a call waiting more than a second is refused. The bridge handles [cancellation](https://modelcontextprotocol.io/specification/2025-11-25/basic/utilities/cancellation) through `notifications/cancelled` with `params.requestId`. It checks cancellation before sending and while waiting for a pipe reply. An already dispatched change may have taken effect. Check status before retrying.
* Close standard input to shut down the bridge. Pending tool calls are cancelled when the reader sees EOF. Disconnecting the bridge leaves the studio's API setting unchanged.

## Named pipe v1

The CLI opens `\\.\pipe\Prisme-light-v1-<session>-<SID>` for the current account and Windows session. The server rejects remote clients. Each connection carries one request and one response in nonblocking message mode. The request is one UTF-8 JSON message of at most 512 bytes. Allow 16,384 bytes for the reply.

```json
{"sent_ms":12345678,"args":["brightness","55"]}
```

Supply exactly these two fields. Replace the example timestamp with the current [GetTickCount64](https://learn.microsoft.com/en-us/windows/win32/api/sysinfoapi/nf-sysinfoapi-gettickcount64) value. The server refuses requests older than one second or dated in the future. The CLI waits up to 500 ms for a busy pipe and 1,500 ms for a reply. A modal dialog can delay processing.

[Implementation and tests](../src/local_api.rs) · [Back to the guide](README.md)
