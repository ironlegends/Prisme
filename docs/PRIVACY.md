# Data and privacy

Prisme runs offline. It has no account client, analytics, crash uploader, online updater or cloud library. For lighting confined to the PC, keep **Govee** off and leave **LAN** rows disabled. Use direct USB, the graphics card or the RAM. Leave **Local API** off unless you need it.

## What leaves the process

| Feature | Destination and data |
| --- | --- |
| Supported USB lights | The selected device receives lighting commands and colors. |
| [RAM lighting](OPENRGB.md#light-the-ram) | A Windows named pipe connects Prisme to a second copy of itself with administrator rights. It carries colors, and only accepts the process that Prisme opened. |
| [Optional OpenRGB server](OPENRGB.md#start-openrgb-automatically) | The local server at `127.0.0.1:6742` receives inventory queries and selected output colors. Other programs on the PC can reach it. With approval it can start with Prisme and scan the selected device groups before sync. |
| [Local API](API.md) | A separate named pipe accepts limited scene and playback commands from the same Windows user and session. Access ends when you disable it or quit. |
| [MCP bridge](API.md#optional-local-mcp-bridge) | A local client starts `Prisme.exe --mcp`. Standard input and output carry tool calls, public effect names and limited status. Controls require **Local API**. A third-party client may forward results according to its own settings. |
| [Govee](NETWORK.md#use-a-govee-light) | Discovery uses UDP `239.255.255.250:4001` with a hop limit of one or a direct candidate. Prisme listens for replies on `0.0.0.0:4002`. Only the explicitly paired address receives status requests, power, brightness and sampled colors on port 4003. UDP identity checks do not authenticate the lamp. |
| [WLED and DDP](NETWORK.md) | Each confirmed private address receives sampled RGB colors over UDP 21324 or 4048. No network scan is needed. |
| [Phone app](README.md#connect-an-iphone) | Off on a fresh setup. A valid `iphone-origin.txt` beside the executable can resume access. Over the private HTTPS route of your own Tailscale network, an approved iPhone receives the Windows computer name, the scene, the devices, the profiles, the sensor values and the rules with their names, triggers and steps. With lighting access, it also receives the list of approved phones. Each device comes with up to 16 of the colors it shows, which can be those of your screen. No screen image or sound is sent. The phone sends typed actions and the names it gives to profiles. |
| [Macros](MACROS.md) | Opt-in rules can read the foreground executable name and send Windows media commands. No general-purpose script runner is included. |

LAN colors can reveal what you are watching. Packets are unencrypted. Check the receiving device and use a trusted network. A lamp can be reachable while its LEDs are off. **Off** in Prisme excludes it from sync. The selected address, network, device fingerprint and LAN layout choice stay in memory for this session. Screen regions can produce one color, one brightness value or separate segment colors. A saved DreamView layout contains the model, device fingerprint, brightness and screen rectangles. It cannot select a light. `--diagnostic` reports local layout information and can probe the loopback SDK. It sends no Govee discovery packet. `--openrgb` queries the SDK.

## What stays on the PC

- Screen and audio analysis runs locally. A profile can pin zones to other monitors but cannot grant [extra screen access](INTERFACE.md#give-a-zone-its-own-screen). An enabled light can reflect captured colors.
- Prisme reads supported SignalRGB registry values and local Govee Desktop settings. It does not require credentials. [Fan profile imports and sensor readings](COOLING.md) are read-only. Hardware monitoring uses Windows, NVML and optional existing local sources.
- The list of running applications stays in memory for 90 samples and is never written to a file. An approved phone can read [who is using the PC](MONITORING.md#see-who-is-using-the-pc) while that page is open, over the same private route: names, icons and file paths of the applications, with their usage, start time, signature and type of account. It keeps none of it once the app is closed. Prisme does not read command lines, which can hold a password or a key, nor window titles. It checks a signature on request, without going online.
- Most settings live under `%LOCALAPPDATA%\Prisme`. Layouts, language, scenes, rules and imported lighting settings can be plain text. A separate `profile.json` beside the executable can contain device fingerprints and positions.
- The fan profile archive, saved simulation settings and [local snapshots](SNAPSHOTS.md) use Windows DPAPI for the current account. This protection does not cover exported JSON and CSV files. Keep backups, local copies, logs and history private. File names, process names and device settings may identify your setup.
- To back up settings, exit Prisme, copy its local data folder and keep any separate `profile.json`. Exclude `openrgb-start.bin` so a manual restore cannot reinstate an earlier startup approval. Restore protected files under the same Windows account. Keep the original fan profiles for migration to another PC.

## Check the running processes

With Python and `psutil` available, run this sampler from the source directory.

```powershell
python .\tools\monitor_network.py --seconds 120 --period 0.5
```

The [0.6.1 results](validation/README.md#earlier-hardware-and-network-observations) are the last network observations and give their configuration and time interval. They predate the phone app. A socket snapshot can miss short connections and traffic relayed by a system service. It does not inspect packets. Windows, third-party software and connected lights have their own network behavior. Fetching build dependencies and publishing source to GitHub are separate development operations.

[Back to the guide](README.md)
