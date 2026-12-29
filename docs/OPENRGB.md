# OpenRGB and native lighting

Prisme can drive the [EVGA GeForce RTX 3080 FTW3 Ultra LHR](#light-the-graphics-card) and [two Corsair Vengeance RGB Pro DDR4 modules](#light-the-ram) without OpenRGB. For other hardware, check the [model list and test results](COMPATIBILITY.md#device-support) before setting up a [local SDK server](#use-a-local-sdk-server).

## Light the graphics card

Prisme talks to the card through the NVIDIA driver already on the PC. It opens no other program and asks Windows for no permission.

1. Close SignalRGB and EVGA Precision X1. Prisme refuses to sync the card while one of them is running.
2. Open **Devices**. When this exact card is installed and your imported layout contains it, the page shows **EVGA RTX 3080** and selects it, like the USB lights. Choose **Selected** to leave it out.
3. Choose **Screen source**, then press **Sync**.

The card has four zones of one color each: front, end plate, back and a header that may have nothing connected. The last color stays when sync stops. Nothing is saved in the card, so a full shutdown brings back the effect it had before.

If the card stops answering, Prisme tries once more, then leaves it alone and keeps the other lights running. The message names the register and the NVIDIA status. Press **Apply** to try again, or **Sync** when nothing else is lit.

Two programs never drive the card at once. An OpenRGB opened outside Prisme blocks the card until you select it. If that server lists the card, it keeps it and Prisme sends the colors to the server, whatever the choice under the card.

### What Prisme sends to the card

Prisme accepts one card only, with the PCI identity `10DE:2216` and `3842:4897`. It refuses the other EVGA cards that use the same lighting chip, and a PC with two of these cards.

| Moment | Register | Bytes |
| --- | --- | --- |
| Sync starts, before any write | Read `B1` | Six bytes that begin with `05 FC 2D`. Anything else stops here |
| First image, then about every ten seconds | Write `B2`, then read `C0` | `04 C6 EB EA 15` wakes the lighting. The card answers with its four modes |
| Each image | Write `C1` to `C4` | `04 FF` then red, green and blue, one register per zone |
| First image, or if the card left this mode | Write `C0` | `09 01 01 01 01 FF FF FF FF 01` sets one fixed color per zone and keeps the LED counts |

The chip sits at I2C address `2D` on port 1. It does more than lighting, so `src/evga.rs` refuses every other register before the call. That includes `90`, the only known command that saves to the card.

The request structure comes from the [NVIDIA headers](https://github.com/NVIDIA/nvapi) and the two function numbers from [nvapi-sys](https://crates.io/crates/nvapi-sys), both under the MIT license. The registers were written down as facts before the Rust code was started. No OpenRGB code is used.

## Light the RAM

The modules sit on the SMBus of the motherboard, which Windows keeps for administrators. Prisme stays an ordinary program. After one Windows prompt, it opens a second, hidden copy of itself that only sends colors to the RAM and closes with the first one.

You need:

- an ASRock Z690-C/ac with DDR4 modules whose part number starts with `CMW`, both read from Windows without touching the bus, and an imported layout that contains them. Otherwise, Prisme leaves the RAM to OpenRGB
- a Windows account that is an administrator. With the password of another account, the second copy cannot reach the first one
- [PawnIO](https://pawnio.eu/) 2.2 or a later 2.x, already installed. Prisme does not install drivers
- `SmbusI801.bin` from [PawnIO.Modules 0.2.11](https://github.com/namazso/PawnIO.Modules/releases/tag/0.2.11), placed beside `Prisme.exe`. Prisme only accepts the file whose SHA-256 is `a0f7d066e7efda28c0e754c1f52dbd8dc280d388ba8575b514a80cb67490530c`

1. Close SignalRGB, iCUE, ASRock Polychrome and OpenRGB. Prisme refuses to light the RAM while one of these apps, or the SignalRGB service, is running. It does not check the other background services.
2. Stop sync, open **Devices** and choose **Use** on **Corsair Vengeance Pro**. Accept the Windows prompt. If you decline, the other lights still work.
3. Choose **Screen source**, then press **Sync**.

Windows asks again the first time you use the RAM after opening Prisme. The phone can turn the RAM on once it has been accepted on the PC. The last color stays when sync stops. Prisme saves nothing in the modules, so cutting the power should bring back the effect they had before.

The prompt trusts `Prisme.exe` as it is on the disk. Accept it only right after you choose **Use**. While Prisme is open, no program can replace that file.

**SPD protection is off** under the RAM means that the BIOS leaves the identity chips of the modules open to writes. Prisme shows it until sync starts, then only in **Engine and device details**. It still lights the RAM, because it only writes to the lighting controllers. Without this protection, a hardware fault on the bus, or another program that ignores the shared lock, could change one of these chips and stop the PC from starting. The setting is called **SPD Write Disable** in the BIOS of some motherboards. Prisme reads it again after sleep.

**Blocked by SignalRGB** under the RAM means that the SignalRGB app or its service is running. Two programs on this bus at once can freeze the modules. If only the service runs, or starts during sync, Prisme leaves the RAM alone and keeps the other lights running. Stop **SignalRgb.Service** in Windows Services, then press **Sync** or **Apply**. This does not hold back an external OpenRGB server that lights the RAM itself.

Prisme sends nothing while the PC goes to sleep, and identifies the modules again when it wakes up.

If one module does not answer, Prisme lights the other one and says which is missing. If a module stops answering during sync, Prisme leaves the RAM alone and keeps the other lights running. Press **Apply** to try again. If **Devices** asks for the Windows permission, choose **Use** first.

### What Prisme sends to the RAM

A chip that stores the identity of each module sits on the same bus. Changing it can stop the PC from starting, so `src/vengeance/bus.rs` refuses every address, command and length that is not in this table. There is no scan.

| Moment | Address `59` or `5B` | Bytes |
| --- | --- | --- |
| Recognition | Read `43`, then `44` | The lighting controller answers `1A` to `1C`, then `01`, `03` or `04`. Any other answer stops here, before any write |
| Recognition | Write `61`, then `21` | `00` each. They select the identity sheet and do not change the light |
| Recognition | Read `40` 32 times, then `42` | Identity `1C 1B`, model `00 01` or `01 01`, protocol 4 or later, and a matching checksum |
| Each image | Write block `31` | `0A`, ten colors in red, green and blue, then a checksum |

An image takes one write, at most every 33 milliseconds per module. When the bus is busy or the exchange times out, Prisme sends it again, twice at most. Any other error stops at once, and the module is identified again before the next image. Every exchange holds the `Access_SMBUS.HTP.Method` lock that monitoring programs share.

The addresses, commands and checksum were written down as facts before the Rust code was started. The PawnIO calls come from its public header. No OpenRGB code is used.

## Read the counters

Prisme skips duplicate colors independently for each target. When the scene keeps producing frames, Prisme can refresh an unchanged target once a second. When a scene stops producing frames, only the graphics card and the RAM are refreshed, about every ten seconds. Changing the source clears the comparison.

A mostly static device can therefore show fewer updates than another one. The graphics card and the RAM each have their own line, **Frames**, that counts the images they accepted. Sending a frame to an external server does not confirm a physical write.

## Use a local SDK server

OpenRGB runs as a separate program. It scans the hardware. Prisme reads the inventory over SDK 6 at `127.0.0.1:6742`. Stop sync and close competing RGB apps before starting a server. Other programs on this PC can reach it.

> [!WARNING]
> OpenRGB can change lighting during detection, even with sync off. The detection groups limit which drivers look for devices. OpenRGB can still enumerate hardware buses.

In **Devices**, open **OpenRGB** if the link appears. Otherwise use the **OpenRGB server** card directly.

- **Existing server.** Restrict it to the local address above. Choose **Check OpenRGB** or the refresh icon. This reads the current inventory without starting another scan. Prisme leaves this server running when it exits.
- **Portable kit.** [Prepare OpenRGB 1.1 x64](#prepare-the-portable-kit) separately. Choose the smallest set of groups you need, then **Start OpenRGB** and confirm. Prisme checks the inventory after startup. Each launch uses a fresh configuration and normal Windows permissions. RAM access may be unavailable.

| Detection group | Enabled detectors |
| --- | --- |
| Corsair and EVGA (default) | Corsair DRAM and the EVGA card above |
| Razer | BlackWidow V4 X, Goliathus Extended, Base Station Chroma |
| USB | 101 of the 111 [USB entries](../tools/tests/fixtures/openrgb/peripherals.tsv) |
| GPU | The 146 [graphics entries](../src/openrgb/graphics.tsv) |

All four groups together enable **252 detectors**. One detector can recognize several models, as Corsair DRAM does. Choose **Stop OpenRGB** before changing groups. The portable server closes with Prisme. A changed listener, an unverified executable or a modified base filter blocks use of the managed server.

Use an external server for the Corsair iCUE LINK System Hub and the ten SteelSeries Apex 5, 7, 9 and Pro variants. Their OpenRGB drivers restore the hardware mode or release the keyboard on shutdown. The portable server cannot guarantee that cleanup when it stops.

### Start OpenRGB automatically

In **Devices → OpenRGB**, choose the detection groups, turn on **Start OpenRGB automatically** and confirm once. This saves permission for future Prisme launches. It does not turn on sync or save device selections. The server starts silently with the studio. The command line and the RAM helper never start it.

Prisme verifies all 22 program files and the base filter before asking. Windows protects this account’s choice with DPAPI. Profiles and [local snapshots](SNAPSHOTS.md) exclude it. The approval covers the kit location, package, effective filter, local endpoint and launch policy. Changing groups or moving a verified kit requires fresh consent. A damaged kit cannot be approved. A busy port, conflicting software, elevated token or unavailable desktop prevents launch. Prisme leaves an existing server alone.

Turn off the option to revoke permission. **Stop OpenRGB** closes the current managed server separately. Prisme never elevates the SDK server. If the RAM needs PawnIO, close OpenRGB and use the separate [Windows authorization](#light-the-ram). The option grants no motherboard access and has no effect on cooling.

### Select additional Direct devices

Prisme checks the controller type, mode and LED layout reported by OpenRGB. The device picker appears only for eligible controllers already in per-LED **Direct** mode. In the English interface the button is called **Live**. The dedicated EVGA and Vengeance RGB Pro mappings are separate.

1. Stop sync and turn off Prisme’s USB selection. With the managed Razer group alone or alongside Corsair and EVGA, the native ASRock and Chroma ARGB outputs can stay selected if all other devices match the three Razer layouts. In an external server, set a supported device to per-LED **Direct** mode before checking the inventory.
2. On the OpenRGB card, choose **Live**, then a device. Select **Center** or **Outline** and a direction, or **Solid** for one color. Choose **Off** to remove the mapping. Select up to four devices with 1–512 LED slots each.
3. Open **Details** to review the selected devices. Choose **Use** for the OpenRGB output, then **Sync**. Prisme checks the inventory again before sending colors. If it has changed, refresh and select the devices again. Direct mappings last only for the checked connection.

**Grid** uses the keyboard layout reported by OpenRGB. Wide keys sample their center. LEDs without coordinates follow the middle row. **Zones** restarts the outline for each fan or the center line for each strip. Both offer two directions and appear only when OpenRGB supplies a usable layout.

**Layout · Prisme** sends the studio’s calibrated colors to a matching Razer BlackWidow V4 X, Goliathus Extended or Base Station Chroma. Enable the corresponding studio zone first and close Synapse. The keyboard needs the same 112 key positions in its 6 × 22 grid. Other layouts keep the standard choices. Studio mappings keep the device brightness control on an authorized phone. Prisme sends only LED colors through Direct. It leaves the device mode and hardware brightness alone. Keep Govee LAN control separate from servers that list a Govee device.

The [USB model table](../tools/tests/fixtures/openrgb/peripherals.tsv) lists 111 models checked with simulated HID and SDK transports. A generic entry in the menu alone does not establish compatibility. Prisme skips remote, virtual and hidden controllers, Direct modes marked for automatic saving, the SteelSeries Rival 5 and the Razer Addressable controller. OpenRGB 1.1 sends 80 slots per Razer port even with a shorter layout. Use Prisme’s USB driver for the six 40-point channels. Leave the device mode and configuration unchanged during sync.

The [graphics card table](../src/openrgb/graphics.tsv) covers 146 ASUS, Gigabyte and MSI models on a local OpenRGB 1.1 server. Prisme checks the controller family, local bus address and required firmware against the exact model before using its reported Direct mode and zone geometry. The SDK reports one to ten logical slots. A single slot follows one color. The native EVGA driver stays separate.

The [Corsair table](../src/openrgb/components.tsv) adds six DRAM models and the iCUE LINK System Hub. The memory needs DRAM protocol 4 or later with Direct active. Keep the SignalRGB service, iCUE and ASRock Polychrome closed. Prisme checks for conflicting apps about every 750 ms during sync. A detected memory conflict cancels pending writes and stops an SDK session that uses RAM. The native RAM driver keeps its original limits.

For the hub, every exposed zone must be an LX RGB (18 slots), QX RGB (34), RX RGB or RX RGB MAX (8 each). Other combinations, including pump and LCD zones, are skipped. Prisme sends lighting only. It does not change fan speeds or configure ports.

## Troubleshoot detection and output

- **Server offline**: Check the listening address and port. Running `Prisme.exe --openrgb` queries only an existing TCP server.
- **Check again** — Refresh the inventory after two minutes or whenever devices change. Prisme checks it again before output. Stop sync before changing modes or zones. If the SDK reports a different EVGA LED order or Corsair memory address, Prisme stops before the next command. A command already in flight cannot be recalled.
- **USB conflict** — Limit the SDK server to the GPU and RAM before using direct USB output.
- **Incompatible reply** — Check SDK 6, unique device identities and per-LED Direct mode. The memory profile expects addresses `0x59` and `0x5B`.
- **RAM exchange interrupted**: `PawnIO, 2` means that its driver is not installed. `433` after an address means that no module answered there. `SmbusI801.bin` means that the file is missing or is another version.
- **Frozen RAM lights**: Shut the PC down, switch the power supply off, press the power button a few times, then start again. A normal restart may keep the modules powered.
- **OpenRGB frames replaced** — While a transfer is busy, Prisme keeps the newest frame. Verify visible light separately. See the [0.6.1 results](validation/README.md#earlier-hardware-and-network-observations) for comparisons.

## Prepare the portable kit

Skip this step if you already have a local SDK server. The Windows guide looks for the portable kit beside Prisme, a running OpenRGB process and the usual installation under Program Files. It never probes the server.

Open `Prisme-Start.exe`. Choose **Download OpenRGB**, then **Choose ZIP**. You can select a previously downloaded archive offline. The guide verifies the ZIP and bundled filter, then creates `OpenRGB-1.1-x64` beside Prisme. It leaves an existing folder alone. **Kit found** means the executable and filter are present. Prisme checks all 22 program files and the filter again before starting the server.

For manual preparation with the [Python tool](../tools/prepare_openrgb.py), follow these steps.

1. From [OpenRGB releases](https://openrgb.org/releases.html), download **1.1 → Windows → x86 64-bit → Portable (.zip)** into the extracted Prisme folder. Leave it zipped.
2. With [Python 3.11 or later](https://www.python.org/downloads/windows/) available, open PowerShell in that folder and run the command below. The destination folder must be new.

```powershell
python .\tools\prepare_openrgb.py .\OpenRGB_1.1_Windows_64_8e16de2.zip .\tools\Prisme.json .\OpenRGB-1.1-x64
```

The tool checks the archive SHA-256 (`63291726c6fc84eb479ef2ee752e97e1187f6ce9c49fd27eee40ded588a8172a`) and filter before extracting. It never launches OpenRGB or installs a driver. The upstream ZIP includes PawnIO modules and its executable is unsigned. If verification fails, stop and check the exact version.

When ready to scan, [choose the detection groups and confirm startup](#use-a-local-sdk-server). Leave automatic startup off unless you want a scan on future launches. Source builds can supply the matching detector catalog instead of the packaged `tools\Prisme.json`.
