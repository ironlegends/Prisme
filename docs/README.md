# Studio guide

Read [QUICKSTART.txt](../QUICKSTART.txt) to start in local preview. Pick the task you want to do.

| Task | Guide |
| --- | --- |
| Choose the screen, move devices or match colors | [Lighting and layout](INTERFACE.md) |
| Find compatible hardware and known limits | [Compatibility](COMPATIBILITY.md) |
| Update or roll back the executable | [Offline update](UPDATE.md) |
| Review or restore saved settings | [Local snapshots](SNAPSHOTS.md) |
| Keep several SignalRGB layouts | [Import and restore](IMPORT-SIGNALRGB.md) |
| Light a graphics card, RAM or an OpenRGB Direct device | [OpenRGB](OPENRGB.md) |
| Compare OpenRGB with native lighting and check the test limits | [Windows qualification](OPENRGB-QUALIFICATION.md) |
| Connect a Govee light, or a WLED or DDP strip | [Network lighting](NETWORK.md) |
| Read sensors, see [which application uses the PC](MONITORING.md#see-who-is-using-the-pc) or set a visual alert | [Monitoring](MONITORING.md) |
| Control the fans, or simulate a curve | [Cooling](COOLING.md) |
| Animate layers and share effects | [Effects](EFFECTS.md) · [Effect packs](PACKS.md) |
| Tune the audio response or follow movement | [Audio and motion](AUDIO.md) |
| Automate scenes and sequences with rules | [Macros](MACROS.md) |
| Control Prisme from an iPhone | [Connect an iPhone](#connect-an-iphone) |
| Switch languages | [Languages](LANGUAGES.md) |
| Use PowerShell, a named pipe or MCP | [Commands and local API](API.md) |
| Check network activity or find local files | [Data and privacy](PRIVACY.md) |
| Trace a command from the window to the engine | [Windows app](../src/README.md) · [User interface](../src/ui/README.md) |
| Change the code | [If you change this, read that](CONTEXT.md) |
| Rebuild or verify a change | [Build and test](BUILD.md) · [Results](validation/README.md) |

## Connect an iPhone

Prisme includes the phone app. A fresh setup leaves access off. A valid `iphone-origin.txt` beside `Prisme.exe` lets a normal launch resume the configured private route.

Use Tailscale 1.106.4 on Windows with private HTTPS and a rule allowing only your one to four untagged iPhones or iPads on TCP 10443. Prisme checks the route and refuses Funnel or conflicting routes. It does not change your access policy.

1. Connect your iPhone to Tailscale. Exit Prisme from the tray. In PowerShell beside the executable, run `.\Prisme.exe --iphone`. Keep Windows unlocked and open **Trusted phones**.
2. Choose **Arm locally**. After the route check, choose read-only or lighting access. **Lighting access also permits changing fan modes and curves on a [qualified setup](COOLING.md)** and can remain active while Windows is locked. Calibration stays on the PC.
3. Scan the first QR with Camera and open Safari. Choose **Add approved phone** and scan the second QR within two minutes. Keep both codes private.
4. Enter the six digits shown on the phone into Prisme on the PC. Choose **Compare**, complete the passkey prompt and approve only the expected phone and rights on the PC.

Choose **Stop** to close the temporary route. To withdraw access, choose **Revoke selected phone** and confirm. The separate `--iphone-studio` mode requires its own enrollment and keeps outputs off.
