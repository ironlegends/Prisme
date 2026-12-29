<p align="center"><img src="docs/images/logo.svg" alt="Prisme" width="112"></p>

<h1 align="center">Prisme</h1>

<p align="center"><b>The SignalRGB alternative, built in Rust.</b><br>No account. No ads. No telemetry. Works offline. Lighter on your PC.</p>

<p align="center">Works with <b>Govee</b>, <b>WLED</b>, <b>Razer</b>, <b>Corsair</b> and <a href="#devices">many more</a>.</p>

<p align="center"><a href="https://github.com/ironlegends/Prisme/releases/latest"><img src="https://img.shields.io/badge/Download-Windows%2011%20x64-0078D4?style=for-the-badge" alt="Download for Windows 11 x64"></a></p>

<p align="center">
  <a href="https://ironlegends.github.io/Prisme/">Website</a> ·
  <a href="#get-started">Get started</a> ·
  <a href="#features">Features</a> ·
  <a href="#cooling">Cooling</a> ·
  <a href="#prisme-and-signalrgb">Compare</a> ·
  <a href="#devices">Devices</a> ·
  <a href="docs/README.md">Guides</a>
</p>

<p align="center"><img src="docs/images/hero.webp" alt="The Prisme lighting page playing five effects in turn: northern lights, a retro sun, a kaleidoscope, a rainbow and a lava lamp. The drawings of a keyboard and a light strip follow the colors" width="100%"></p>

## Performance

One small program for your lights, your cooling and your iPhone, without Electron and without an installer.

<p align="center"><img src="docs/images/performance.svg" alt="Bar chart. Processor: 0.70% for Prisme and 2.81% for SignalRGB, 4× less. Memory: 107 MiB for Prisme and 766 MiB for SignalRGB, 7× less. GPU: 0.92% for Prisme and 3.85% for SignalRGB, 4× less" width="720"></p>
<p align="center"><sub>While the lights follow a video · <a href="docs/validation/README.md#processor-and-memory-while-the-lights-follow-a-video">Full results</a></sub></p>

## Features

### Screen ambience

Your lights follow the picture on your screen, live. With several screens, each device can [follow the one you choose](docs/INTERFACE.md#give-a-zone-its-own-screen).

<p align="center"><img src="docs/images/ambience.webp" alt="The Lighting page in motion: Screen ambience turns a sunset over the sea, then fireworks, into soft colors, and the drawn keyboard and light strip take them at the same time" width="100%"></p>

### Effects

Pick one of 250 built-in scenes, or an effect that follows your sound or a temperature. You can also paint the LEDs, or [make your own effect](docs/EFFECTS.md): to start, import the sample [Dawn](examples/Dawn.prisme-fx.json) in **Lighting → Layers**.

<p align="center"><img src="docs/images/effects.webp" alt="The Discover page with twenty effect cards, among them a kaleidoscope, a city at night, a retro sun, Saturn, fireflies, a lava lamp and a butterfly" width="100%"></p>

### Automations

Your lights react when an app opens, at a set time, when you leave the PC, on battery or with a shortcut. Light rules keep running while the PC is locked or its screen is off. Open **Macros**, start from a template, then turn on **Enable for this session**. The [Macros guide](docs/MACROS.md) covers every trigger.

<p align="center"><img src="docs/images/automations.webp" alt="The Macros page: the rule Movie night being edited, started by the app movies.exe, next to the five rules of the layer Every day" width="100%"></p>

### Monitoring

Follow your processor, memory, graphics card and temperatures on four pages of cards. Click a peak to see which app caused it.

<p align="center"><img src="docs/images/monitoring.webp" alt="The Monitoring page: four dials for the processor, the memory, the graphics card and its temperature, the curve of the processor, and the apps that use it the most" width="100%"></p>

### On your iPhone

Change the effect, the brightness, a profile or a rule, and see what uses your PC. Phone access stays off until you [connect your iPhone](mobile/REMOTE-TRUST.md#connect-an-iphone) over [Tailscale](https://tailscale.com).

<p align="center"><img src="docs/images/phone.webp" alt="Three screens of the iPhone app: the studio with the current effect and the saved profiles, the list of effects, and the settings of one effect" width="82%"></p>
<p align="center"><img src="docs/images/phone-control.webp" alt="Three screens of the iPhone app: the automations of the layer Every day, the processor with the apps that use it, and the fans with their speeds" width="82%"></p>

<details>
<summary><b>More screens: layout, layers and devices</b></summary>

<p align="center"><img src="docs/images/layout.webp" alt="The Layout page: a keyboard placed over the northern lights, with handles to move, resize and turn it, and the list of devices on the right" width="100%"></p>
<p align="center"><sub><b>Layout</b> · Place each device on the picture, and its lights follow that spot</sub></p>

<p align="center"><img src="docs/images/curve.webp" alt="The Layers page: ribbons drawn over a sunset, and a curve with four points that sets how the layer fades in and out" width="100%"></p>
<p align="center"><sub><b>Layers</b> · Stack up to eight of them, and animate each one with a curve or with the bass, the mids and the treble</sub></p>

<p align="center"><img src="docs/images/devices.webp" alt="The Devices page with a drawing of eight devices and a switch for each output" width="100%"></p>
<p align="center"><sub><b>Devices</b> · Each one has its own switch</sub></p>

</details>

## Get started

1. Download the ZIP from the [latest release](https://github.com/ironlegends/Prisme/releases/latest), then choose **Extract All**.
2. Open **`Prisme-Start.exe`**. It checks that Windows has the Microsoft Visual C++ files that Prisme needs, and shows you where to get them if they are missing.
3. Choose **Open Prisme** and pick a scene in **Discover**, or your screen with **Screen source** in the bottom bar. This is a preview: nothing reaches your lights yet.
4. In **Devices**, turn on the ones you want. Click a device to place it.
5. Close any other program that controls these lights, then press **Sync**. **Pause** stops the capture and the output.

<details>
<summary><b>Check your download, change the language, bring your SignalRGB layouts</b></summary>

- **Check your download:** the programs are not signed, so Windows may warn you. In PowerShell, run `Get-FileHash .\Prisme-*.zip` in the download folder, then compare the result with `SHA256SUMS.txt` in the same release. If they differ, delete the file.
- **Language:** Prisme starts in English. Choose one of 23 languages in **Settings → Language**.
- **Coming from SignalRGB:** Prisme can [read your layouts and device settings](docs/IMPORT-SIGNALRGB.md), but not SignalRGB's own effects.

</details>

## Cooling

<p align="center"><img src="docs/images/cooling.webp" alt="The live Cooling page: five fans and a pump with their percentage and speed, then three curves with the current temperature" width="100%"></p>

- **Try:** draw a fan curve and see how it would react. This never changes a fan speed, so keep your cooling software running.
- **Control:** Prisme can also set real speeds, with your own curves, a manual mode and a calibration. This takes a separate cooling program, which the download does not set up. It only works with very few PC setups for now. Support for more is in development.
- **Safety:** a fan that Prisme controls goes to 100% at 80 °C or when it stalls, even in manual mode.
- **Your hardware:** Prisme recognizes 297 model groups: 249 motherboards, 39 graphics cards, three fan controllers and six families of all-in-one coolers. It can't drive most of them yet. To check yours, open PowerShell in the extracted folder and run `.\Prisme.exe --check-cooling`.

The [Cooling guide](docs/COOLING.md) explains the curves, the simulation and the limits.

## Prisme and SignalRGB

| | Prisme | SignalRGB Free | SignalRGB Pro |
| --- | --- | --- | --- |
| **Price** | Free | Free, with extras to buy | Paid plan |
| **Account** | None | For the full free library | Needed |
| **Ads** | None | Yes | Removed from the app |
| **Telemetry** | None | Usage, crash and performance data | The same |
| **Offline** | Yes | After a first start online | The same |
| **Devices** | 572 | 6,000+ | 6,000+ |
| **Effects** | 250 | Standard library | 250+, and 20+ audio visualizers |
| **Game effects** | In development | Bought one by one | 45+ |
| **LCD screens** | In development | With limits | Yes |
| **Automations** | Rules with up to 32 steps | 2 macros | Unlimited macros |
| **Monitoring** | 24 hours of history, by app | Basic | 24 hours of history, custom dashboards |
| **Fan curves** | Custom, on [very few PCs](#cooling) for now | 5 presets | Custom |
| **LED color tuning** | Yes | No | Yes |
| **Local API** | Yes | No | Yes |
| **Phone control** | iPhone app | No | Phone browser, through SignalRGB's website |
| **System** | Windows 11 | Windows 10 and 11, Linux in beta | The same |

## Devices

**572 compatible devices, and more in development.** The [compatibility guide](docs/COMPATIBILITY.md#device-support) lists every model and says how each one was checked, on real hardware or in simulation. It also lists 17 more Govee models that are not counted here, because their support is not confirmed yet.

| Connection | What Prisme can light |
| --- | --- |
| **USB** | Razer BlackWidow V4 X, Goliathus Extended Chroma, Base Station Chroma and Chroma Addressable RGB Controller. ASRock Z690-C/ac motherboard |
| **[Graphics card and RAM](docs/OPENRGB.md)** | EVGA GeForce RTX 3080 FTW3 Ultra LHR. Corsair Vengeance RGB Pro DDR4 on an ASRock Z690-C/ac, with [PawnIO](docs/OPENRGB.md#light-the-ram) |
| **[Govee](docs/NETWORK.md#use-a-govee-light)**, on your network | 301 models, one light at a time. 157 of them can show several colors at once: 32 with a layout you choose in Prisme, 125 with one made in Govee Desktop. The others take a single color |
| **[WLED and DDP](docs/NETWORK.md#connect-a-wled-or-ddp-strip)**, on your network | Up to four strips in total, with up to 490 LEDs each on [WLED](https://kno.wled.ge) or 480 on DDP |
| **[OpenRGB](docs/OPENRGB.md#select-additional-direct-devices)** | 264 more models, up to four at a time: 146 graphics cards, 111 keyboards, mice, headsets, mats and strip controllers, six RAM models and the iCUE LINK hub |

Only the last row needs OpenRGB, a separate free program. `Prisme-Start.exe` helps you prepare [version 1.1](https://openrgb.org/releases.html), or Prisme can use one that already runs on your PC. When OpenRGB starts, its own scan can change your lights before you press **Sync**.

## Privacy

Your screen, your sound and your settings are processed on your PC. There is no cloud library, no crash report and no online updater. Only two things can leave your PC, when you turn them on:

- **Colors**, to a light on your home network.
- **What the iPhone app shows**, to a phone you approved: your PC's name, lights, sensors, fans, profiles, rules and running apps.

[Data and privacy](docs/PRIVACY.md) lists every connection, on the PC and outside it, and shows how to watch them yourself.

## Update or remove

- **Update:** exit Prisme from its tray icon, then extract the new ZIP into a new folder and open it. Your settings are in `%LOCALAPPDATA%\Prisme`. If there is a `profile.json` or an `iphone-origin.txt` beside the old program, copy it too. [Offline update](docs/UPDATE.md) does it with a check and a way back.
- **Remove:** exit Prisme and delete the extracted folder. Delete `%LOCALAPPDATA%\Prisme` too if you no longer want your profiles and settings.

## For developers

```
src/        the Windows app: effects, capture, devices, interface
mobile/     the iPhone app, embedded in the program when it is built
locales/    the translations
tools/      build, update and measurement scripts, with every test
proof/      the raw files behind the measurements
docs/       the guides
```

| You want to | Open |
| --- | --- |
| Build Prisme or run the tests | [Build and test](docs/BUILD.md) |
| Change something in the code | [If you change this, read that](docs/CONTEXT.md) |
| Propose a change | [Contributing](.github/CONTRIBUTING.md) |
| Report a vulnerability in private | [Security](.github/SECURITY.md) |
| Control Prisme from a script or an AI assistant | [Commands and local API](docs/API.md) |
| Follow the visual style | [Design](DESIGN.md) |

`.\tools\build.ps1` checks the format, runs the linter and the tests, then builds the program. The iPhone app and real fan speeds need the [options of the build guide](docs/BUILD.md#build-variants). `python -X utf8 tools\tests\run_all.py` runs every check that needs no light, fan or phone.

## License

Prisme is open source under the [Apache License 2.0](LICENSE). [NOTICE](NOTICE) gives the attributions, and [THIRD-PARTY.txt](THIRD-PARTY.txt) covers the libraries, with `THIRD-PARTY-COMPLETE.txt` in the ZIP.

---

<p align="center"><sub><a href="https://github.com/ironlegends/Prisme/issues/new/choose">Report a bug</a> · Star the repo if Prisme helps you<br>Prisme is an independent project. It is not affiliated with SignalRGB, OpenRGB or any device maker, and they do not endorse it.<br>Product names belong to their owners.</sub></p>
