# Cooling

Start with inventory or simulation and keep your existing cooling software running. The same desktop app can control real fans on very few PC setups for now; support for more is in development. Six outputs were qualified on an ASRock Z690-C/ac and RTX 3080 setup. A model match alone never qualifies a PC.

## Physical control

Physical control requires an existing, separately configured worker. Neither installation nor desktop startup creates a scheduled task or starts a new worker. Only a separately configured worker writes to fans. The [single-fan mode](#supervised-single-fan) stays inactive on installation and upgrade. It checks the hardware first and keeps running when Prisme closes. The current task is `Prisme Cooling` and runs `Prisme-Cooling.exe`. For older names, see [existing installations](#existing-installations).

![The live page: five fans and a pump with their speed and mode, then the three curves and their temperature](images/cooling.webp)

**While the worker controls the fans, keep other fan software closed.** The program stops as soon as it sees another controller, such as MSI Afterburner or SignalRGB. It attempts to hand back the outputs it changed, unless that controller takes all six itself. A channel that already matched the requested setting is watched for changes, not claimed: on shutdown it stays as it was, even if that was manual. Close the other controller, then choose **Restart controller** in **Cooling** and accept the Windows prompt.

After the restart script creates the protected `stop` file, it leaves it in place if the old worker does not exit within 15 seconds or if the script cannot verify a zero exit code. Zero is a software-reported result, not a hardware measurement. A second click cannot clear it. An administrator must independently verify that the old controller is stopped and the firmware or replacement controller has safely taken over before clearing that file. A normal first start does not require this recovery.

- **Outputs:** two case fan groups, the radiator, the pump and the two fan channels of the graphics card.
- **Automatic:** three curves, for the case, the radiator and pump, and the graphics card. Each ends at 100% at 80 °C, and that last point cannot move.
- **Manual:** a fixed percentage per output, never below the minimum of that output.
- **Safety:** at 80 °C, or when a fan stalls, the output goes to 100%, even in manual mode. Before writing, the owner checks that the starting modes and manual commands can be restored. After a reading or command fails, it checks each changed channel against its last command, restores the original mode and setting, then reads both back. It can check commands even when a temperature or tachometer is missing. This requires the worker and driver to remain available. It does not issue new curve commands while a hand-back is unconfirmed or an observed channel has drifted. A partial setting that cannot be identified is left untouched.
- **Calibration:** started from the PC only, one output at a time, and it always returns to normal control.
- **From a phone:** a phone approved for lighting can choose the mode, the manual percentage, the curve and its temperature source, and move the points of the three curves. Calibration stays on the PC.

`Prisme.exe --cooling-status` prints the last state of the program. It fails when the program is not running, when a fan is stalled or when a reading is missing. Temperatures and speeds in Prisme then come from it first.

### Supervised single fan

The Windows package also includes an opt-in worker command, `--cooling-channel`. It runs one explicitly assigned fan instead of the six-output worker. The desktop executable, saved LHM reports, phone, updater and existing scheduled task cannot enable it. Do not run the two modes together. The six-output mode keeps its original hardware checks. The single-fan paths below were tested in simulation only. No new physical output was qualified for 0.8.2.

The installed `Prisme-Cooling.exe` requires an administrator-protected `fan-channel.json` in the worker directory. Its fields are the exact catalogue `model`, the physical `unit` below, zero-based `channel`, a qualified `minimum` of 50–100 percent and `independent_fan` set to true only for an independently mapped fan with a verified tachometer. Never assign a pump, shared header or unknown load. Verify the wiring, minimum, temperature source and exclusive access before any physical use. Keep the file private.

| Candidate | Additional requirements | Temperature and output |
| --- | --- | --- |
| ASRock Z690-C/ac | Exact BIOS version as unit, Core i5-14600K and unlocked NCT6796DR (0xD42A at 0x2A0) | CPU package, index 0 or 1 (hardware output 0 or 3) |
| ASUS models below | Exact BIOS version as unit, Core i5-14600K, explicit `"monitor":"NCT6798D@0290"` and unlocked NCT6798D (0xD42B at 0x290) | CPU package, only listed chassis outputs |
| NVIDIA | One device, exact NVML name and UUID as unit, two channels, 30–100 percent range, policy, target, RPM and both setters | GPU, fan 0 or 1 |
| Aqua Computer OCTO or QUADRO | Unique HID serial as unit, correct product, valid [sensor and configuration reports](https://github.com/liquidctl/liquidctl/blob/292dc561361cfbc0cdee155c26662131fe160989/docs/developer/protocol/aquacomputer.md) | Temperature probe 1, fan 0–7 or 0–3 respectively |

The [ASUS assignments](https://github.com/LibreHardwareMonitor/LibreHardwareMonitor/blob/3d331e3370efb858411f19511373eff65a218701/LibreHardwareMonitorLib/Hardware/Motherboard/SuperIOHardware.cs#L4316-L5365) use the exact catalogue spelling, including the ASUS prefix.

- Indices 0 and 1 correspond to hardware outputs 0 and 3 on PROART B760-CREATOR D4, ROG MAXIMUS Z690 FORMULA, ROG MAXIMUS Z690 HERO, ROG MAXIMUS Z790 DARK HERO, ROG STRIX Z790-E GAMING WIFI II and TUF GAMING B760M-PLUS WIFI D4.
- Only index 0 is eligible on ROG MAXIMUS Z690 EXTREME GLACIAL and ROG STRIX B760-I GAMING WIFI. A mismatched [chip revision](https://github.com/LibreHardwareMonitor/LibreHardwareMonitor/blob/3d331e3370efb858411f19511373eff65a218701/LibreHardwareMonitorLib/Hardware/Motherboard/Lpc/LpcIO.cs#L374-L401), base address or locked monitor stops admission.

For a Kraken radiator fan wired to an eligible independent motherboard header, use the **motherboard** as `model`. The optional `radiator_for` field takes an exact AIO catalogue name and selects the CPU radiator curve. This is a wiring declaration. It never discovers the connection, accesses a pump or grants permission for a USB write. It cannot control fans still connected to the Kraken controller.

The worker samples about once per second and uses the built-in case, radiator or GPU curve. It requests 100 percent at 80 °C or zero RPM. A separate recovery process holds the owner lock and records the original command and any pending change before transfer. Stop the worker with the protected `stop` file. On a missing measurement, failed write or broken pipe, the surviving process checks attribution and attempts to restore and verify the original setting. Another controller taking over, a changed command or a missing driver can prevent recovery. If only a new PWM value was preloaded before an interruption, the original automatic mode stays in charge. The incomplete command blocks a restart until verified. If `channel-active` remains, both modes block. An administrator must independently verify safe operation and that both processes have exited before clearing it. There is no guarantee during a driver hang, a power loss or loss of both processes.

### What the simulation covers

The [test matrix](../src/cooling/compatibility/chips.txt) maps all 249 motherboard groups to 270 chip or family entries. Each number points to a line in the pinned LibreHardwareMonitor source. Twenty-one groups have two entries. Generic family entries exercise alternative register layouts where the source does not distinguish a precise chip. The tests use synthetic registers, including shared bits, seven-bit PWM, separate control and duty, and seven-point curves. They compare the complete image after a simulated writer exit and refuse an external change. A fixture cannot grant hardware access.

Of 297 groups, nine boards, 23 NVIDIA models and two Aqua Computer controllers have conditional direct paths. No new hardware has been physically validated. The other 240 boards still lack an admitted hardware path. The following groups also remain closed to direct writes.

- **16 AMD GPUs.** The simulated [OverdriveN](https://gpuopen-librariesandsdks.github.io/adl/structADLODNFanControl.html) case assumes a verified manual mode and a distinct target in RPM. No such guarantee was established for these models. [ADLX](https://github.com/GPUOpen-LibrariesAndSDKs/ADLX/blob/58f816d5e2d362cdd8ab6962bda0d16d0705d79f/SDK/Include/IGPUManualFanTuning.h) exposes curve and Zero RPM settings. A global GPU tuning reset could also change unrelated settings.
- **Seven NZXT groups.** [GRID+ V3](https://github.com/liquidctl/liquidtux/blob/3b80dafead6f/nzxt-grid3.c#L5-L31) lacks target readback. The [Kraken X](https://github.com/liquidctl/liquidctl/blob/292dc561361cfbc0cdee155c26662131fe160989/liquidctl/driver/kraken2.py#L235-L275) can lose a partly overwritten curve. The [Z3 and later controllers](https://github.com/liquidctl/liquidctl/blob/292dc561361cfbc0cdee155c26662131fe160989/liquidctl/driver/kraken3.py#L557-L608) can report the same current duty for different original curves. [X3](https://github.com/liquidctl/liquidctl/blob/292dc561361cfbc0cdee155c26662131fe160989/docs/kraken-x3-z3-guide.md) exposes only a pump.

### Existing installations

Update the desktop first. It can read and restart the existing `Prisme Ventilation` task and its `Prisme-Ventilation.exe` worker. The desktop updater leaves both in place. A restart refuses two tasks, two workers or a task whose action does not match its name.

Only migrate the worker during a separate maintenance window, after a verified hand-back. Replace the old task and executable together, keeping the same Windows account, permissions, `--cooling-owner` argument and working directory, `C:\Program Files\Prisme Ventilation`. Both names share that protected folder for `live.json`, `stop` and calibration. Never install a second task. Check `--cooling-status` and the active profile afterwards. To roll back, restore the original pair after a verified hand-back, before reverting the desktop.

Keep the existing data paths below. The encrypted archive, simulation drafts, sensor input and exports stay in place across upgrades and rollbacks.

## Read and simulate a fan profile

Open **Cooling** to read the fan profiles already installed on the PC, saved as JSON in format 289. **JSON file…** adds a local profile. The active profile is the one reported at import. Selecting another entry only changes the preview.

Prisme never starts the software that made them or activates one of its profiles. Simulation never changes a fan speed or runs a calibration sweep. The original UTF-8 files stay intact. Prisme keeps a private copy under `%LOCALAPPDATA%\Prisme\Ventilation`, encrypted for the current Windows account. An offline copy or a manually added profile can be used for simulation.

![Cooling cards with an example profile and simulated controls](images/cooling-profile.webp)

`--inspect-fan-profiles` reports saved settings without importing them. `paired_calibrations` counts readable calibration tables with a unique controller and paired speed sensor. `enabled_curve_links` counts how many of these controllers are enabled, not manual, and refer to exactly one curve by name. Neither count proves live RPM, a physical channel match or permission to control a fan.

## Compare a case fan with its firmware controls

Open **Cooling → Settings** and select **Standalone operation and UEFI** under **Imported settings**. Choose a channel. Check the sensor, temperature source, points, delays, hysteresis and limits alongside the reasons that prevent an exact transfer. **Details and calibration** opens that channel. The comparison reads the imported profile. A simulation draft does not update this reference.

During comparison, keep your fan software running. A name, a calibration table or a readable curve cannot establish which physical header drives a fan. Splitters and hubs can represent several rotors with one speed signal. A firmware curve can also use a different temperature source, time scale or start threshold. The comparison never writes firmware or certifies a replacement for the active controller.

An explicit disabled or unrecognized sensor mode blocks attribution of its saved identifier. The channel details, live card and profile export use the same check. Older profiles with no mode field keep their existing display and export checks. The passive adapter and standalone comparison still require an explicit recognized pairing. Numeric values 1 and 2 can identify a recorded pair, but the reported mode remains unknown unless the profile names it.

## Check device compatibility

Run `Prisme.exe --check-cooling` for a one-time local inventory. It reads the BIOS board name, DXGI graphics adapters and present Windows USB IDs. It opens no USB device and makes no fan request. The lab build skips host queries.

| Evidence | What it means |
| --- | --- |
| `detected` | A known manufacturer and product, GPU name or USB family matched. Unknown identities are omitted. Check `inventory` for incomplete Windows queries. |
| `controllable` | Prisme reports the existing pair only when the two identities are unambiguous and the running owner reports a fresh, healthy status with a loaded profile. The diagnostic itself always refuses writes. |
| `physically_validated` | Neither inventory nor replay performs a physical test. This list stays empty. The prior qualification in `--cooling-catalog` covers one ASRock Z690-C/ac and RTX 3080 installation with six outputs. Other PCs with those names still need independent qualification. |

The [catalogue](../src/cooling/compatibility/models.txt) contains 249 motherboard groups, 39 desktop GPUs, three fan controllers and six AIO families. Each row counts once. Extra product strings and USB IDs are aliases. A Kraken family ID cannot identify radiator size. Run `Prisme.exe --cooling-catalog` to obtain the complete source table and licence notice.

### Which backend covers my device?

Look up each detected device’s `family` in the catalogue’s `families` object. The table describes what Prisme can read from a saved LibreHardwareMonitor (LHM) 0.9.6 report if the sensors are present. [Offline replay](#replay-a-recorded-curve-offline) needs a separate V289 profile with a recorded control and speed sensor pair. An inventory or snapshot alone cannot supply that pair.

| Family and groups | Windows identity | Saved LHM evidence | Offline replay | Physical control |
| --- | --- | --- | --- | --- |
| `board` · 249 motherboards | BIOS | Super I/O fan and control entries under the board | LPC | Four NCT6796DR outputs through PawnIO on the qualified rig only |
| `nvidia` · 23 GeForce GPUs | DXGI | NVIDIA fan and control entries | GPU or NVApiWrapper | Two RTX 3080 channels through NVML on that same rig |
| `amd` · 16 Radeon GPUs | DXGI | AMD fan and control entries | GPU | None |
| `aqua` · [OCTO](https://github.com/LibreHardwareMonitor/LibreHardwareMonitor/blob/v0.9.6/LibreHardwareMonitorLib/Hardware/Controller/AquaComputer/Octo.cs) and [QUADRO](https://github.com/LibreHardwareMonitor/LibreHardwareMonitor/blob/v0.9.6/LibreHardwareMonitorLib/Hardware/Controller/AquaComputer/Quadro.cs) | USB | Fan RPM only for cooling inventory | USB if a profile provides the pair | None |
| `grid` · [NZXT GRID+ V3](https://github.com/LibreHardwareMonitor/LibreHardwareMonitor/blob/v0.9.6/LibreHardwareMonitorLib/Hardware/Controller/Nzxt/GridV3.cs) | USB | Fan RPM and control entries | USB | None |
| `kraken_x3` · NZXT Kraken X3 (2007, 2014) | USB | Pump RPM and pump control only | USB | None |
| `kraken` · NZXT Kraken X, Z3, Elite (2023), Kraken (2023), Elite v2 | USB | Pump and fan group RPM and controls | USB | None |

**HWiNFO SM2** is optional. The Windows inventory takes `hwinfo_fan_count` and `hwinfo_rpm` from the same fresh sample. Both are null when sharing is unavailable or stale. The summary uses the dashboard’s original sensor labels. It reports a unique CPU fan (`cpu_fan`), the highest case reading (`case_max`) and a unique pump (`pump`). Missing or ambiguous readings stay null. Zero is a reported zero. The summary excludes IDs and custom names and never assigns a reading to a detected device.

**PawnIO** is a kernel driver. Only the [owner adapter](../src/cooling/replay/direct/board.rs) uses it for cooling, with IntelMSR for CPU temperature and LpcIO for the specific board. The catalogue, inventory and replay never load it. The [driver source](https://github.com/namazso/PawnIO#license) uses GPL-2.0-or-later with a specific exception. The [official modules](https://github.com/namazso/PawnIO.Modules) carry separate LGPL-2.1 terms. Prisme embeds the two modules but does not install the driver.

### Inspect a saved LibreHardwareMonitor report

Use a private, previously saved [LibreHardwareMonitor 0.9.6 data.json](https://github.com/LibreHardwareMonitor/LibreHardwareMonitor/blob/v0.9.6/LibreHardwareMonitor/Utilities/HttpServer.cs) tree. It may contain names and serial numbers. Keep it local. With PowerShell 7, run this from the directory containing the file and Prisme.

```powershell
Get-Content -Raw -Encoding utf8 .\data.json | .\Prisme.exe --check-cooling --lhm
```

The command reads up to 2 MiB from standard input, without connecting to a server, starting a publisher or reading the host. It recognises the motherboard with nested Super I/O sensors, AMD and NVIDIA GPUs, Aqua Computer OCTO and QUADRO, NZXT GRID+ V3 and NZXT Kraken families. It matches USB hardware by VID and PID. When LHM falls back to a device path instead of a unit identifier, Prisme omits that device. A custom label can hide a board or GPU match. Duplicate hardware IDs or inconsistent fan links invalidate the snapshot. The output omits identifiers and custom labels.

`rpm` contains the saved Fan readings in tree order. Zero is a reported zero and null means unavailable. `control_sensors` counts published Control entries. They establish neither permission nor a physical fan pairing. Saved measurements lack a freshness guarantee and never feed the live loop.

For Kraken reports with Fan entries, `lhm_rpm_roles` follows the same order as `rpm`. LHM assigns slot 0 to the pump and slot 1 to the fan group on [Kraken X (170E)](https://github.com/LibreHardwareMonitor/LibreHardwareMonitor/blob/v0.9.6/LibreHardwareMonitorLib/Hardware/Controller/Nzxt/KrakenV2.cs) and [Z3 and later variants](https://github.com/LibreHardwareMonitor/LibreHardwareMonitor/blob/v0.9.6/LibreHardwareMonitorLib/Hardware/Controller/Nzxt/KrakenV3.cs). X3 exposes only the pump. Unexpected slots retain the reported RPM with a null role. Renaming a sensor has no effect.

### Scope and provenance

The table groups exact products by [LHM model](https://github.com/LibreHardwareMonitor/LibreHardwareMonitor/blob/v0.9.6/LibreHardwareMonitorLib/Hardware/Motherboard/Model.cs). For the 248 upstream boards, intersect [product matches](https://github.com/LibreHardwareMonitor/LibreHardwareMonitor/blob/v0.9.6/LibreHardwareMonitorLib/Hardware/Motherboard/Identification.cs) with explicit [Super I/O cases](https://github.com/LibreHardwareMonitor/LibreHardwareMonitor/blob/v0.9.6/LibreHardwareMonitorLib/Hardware/Motherboard/SuperIOHardware.cs). Add the existing Prisme board separately. [NZXT](https://github.com/LibreHardwareMonitor/LibreHardwareMonitor/blob/v0.9.6/LibreHardwareMonitorLib/Hardware/Controller/Nzxt/NzxtGroup.cs) and [Aqua Computer](https://github.com/LibreHardwareMonitor/LibreHardwareMonitor/blob/v0.9.6/LibreHardwareMonitorLib/Hardware/Controller/AquaComputer/AquaComputerGroup.cs) provide the USB keys. The data file retains MPL-2.0. Prisme ships no LHM code or binary.

[liquidctl](https://github.com/liquidctl/liquidctl) covers more USB coolers, but its GPL drivers can initialise and command devices. [CoolerControl](https://gitlab.com/coolercontrol/coolercontrol) targets Linux and adds a daemon. Neither is included or invoked.

### Evidence required before extending physical control

Only the owner can authorize a supervised hardware trial. Keep the device in preview until the trial documents all three checks.

1. Record the exact board or device revision, firmware, signed driver and module versions where applicable. Map every header, splitter, rotor and pump to its command and independent feedback. A shared tachometer leaves the other rotors unverified.
2. Verify minimum running and restart speeds, the pump floor, the 80 °C override and stall response. Compare the requested duty, applied mode and actual rotation. Use simulated faults before any physical trial.
3. Verify a single writer and safe hand-back on shutdown, stale readings, rejected or uncertain commands and loss of the owner. Record fresh mode, speed and temperature after recovery. Any unconfirmed hand-back blocks qualification.

## Read live values

**Cooling → Settings**, the **Motherboard** monitor preset and history CSV include CPU temperature, CPU fan speed, the highest case fan speed and pump speed. A dash or an empty CSV field means unavailable. Zero means the source reported zero. On a card, **Max.** comes from the saved calibration. **NVML ≈** is the driver's intended speed, not proof of physical rotation. [NVIDIA's RPM query](https://docs.nvidia.com/deploy/nvml-api/latest/api/group__nvmlDeviceQueries.html) can report a speed even when a fan is blocked.

Run `prisme.exe --check-gpu-cooling` for a read-only report on a single GeForce RTX 3080 with two NVML channels. Policy 0 is automatic and 1 manual. Targets and indicated percentages can differ. A null field means unavailable, not zero. The number of known controllers that are running and the shared HWiNFO fan count are informational: they do not establish exclusive control or verify a tachometer. No serial number or profile is reported.

### Passive fan adapter

Run `prisme.exe --check-fan-adapter` to see which sources the machine already exposes. It starts no sensor publisher and changes no settings. Use `--check-fan-adapter --case-only` to read just the active profile and local JSON, without WDDM or shared memory. Neither mode is a permit to control.

- **Case:** role-labelled values are separate from `group_evidence`, which follows visible automatic case-like groups in profile order without exposing their IDs. Only a unique, byte-for-byte JSON publisher ID counts; matching labels, RPM or a measurement from HWiNFO alone do not pair two providers. `paired_zero` is a reported zero, `missing` is no matching reading, `not_paired` is no selected sensor, `unresolved_pair` is an unusable recorded link, and `stale` means the exact match is too old and its RPM is withheld. JSON must be on a local fixed disk, not open for writing and no more than 3 s old by both file and producer clocks; a future clock reports `invalid_source` even if the other one is stale. While Prisme reads the file, Windows can refuse to replace it, so a publisher that renames a temporary file over it should retry briefly. The format names None, Default and Custom but does not map numeric codes. The mode is `unknown` unless explicitly named. This is evidence at the group level, not proof of which physical rotor is spinning.
- **GPU:** [Windows WDDM](https://learn.microsoft.com/en-us/windows-hardware/drivers/ddi/d3dkmthk/ns-d3dkmthk-_d3dkmt_adapter_perfdata) reports the main fan of one unambiguous local NVIDIA adapter, independent of an NVML duty target. A partial inventory, linked adapter, or detected topology change is not used. It does not identify individual rotors or provide a producer timestamp. The CLI waits on the OS query; it is not part of a control loop. Zero is unconfirmed, not proof of a stop; missing/unsupported data is null. Test and studio-lab builds do not query either source.

`write_access` is always `refused` here. [NVML](https://docs.nvidia.com/deploy/nvml-api/latest/api/group__nvmlDeviceCommands.html) documents firmware-default control, but not an exclusive handoff or independent per-channel tachometry on this setup. LHM on Nuvoton does not provide independently verified recovery. This diagnostic does not install drivers or bundle HWiNFO. HWiNFO sharing must already be enabled; the [free edition](https://www.hwinfo.com/licenses/) limits shared memory to 12 hours.

### Optional isolated NVML sensor

On Windows, the opt-in `gpu-sensor` build can read the same RTX 3080 values in a headless child. It loads only the existing system NVML and needs neither other fan software nor a network service. It doesn't publish physical RPM or read a motherboard, pump or case fan. An unsupported device or missing value is reported as null. It issues no hardware commands.

For a local comparison, run `prisme.exe --bench-gpu-cooling inline 25` and `prisme.exe --bench-gpu-cooling child 25`. Both retain the same sampler and use three warmup reads and up to 120 measured reads, one per second. The JSON Lines include setup and per-sample durations in microseconds. The child uses a private fixed-size v1 protocol, a three-second startup budget and a 500 ms reply budget. Failure closes the session without retry. Cleanup targets only this child and budgets 80 ms for graceful exit and 250 ms for the final process and reader check. Unconfirmed cleanup is an error, not a guarantee that kernel I/O has stopped. This benchmark requires the separate `gpu-sensor` build and does not change the installed app.

Prisme samples the following local sources about once a second while monitoring, after checking for a running Prisme worker. It rejects future timestamps and readings older than three seconds. No driver, service or data publisher is bundled.

1. If HWiNFO already shares its sensors, Prisme reads [SM2](https://github.com/MintyMods/MintySensorMonitor/blob/master/hwinfo/hwisenssm2.h_v6.11.3917) in memory. The dashboard uses recognized original labels. Ambiguous CPU or pump readings stay blank. In **Cards → Simulate → RPM**, choose a published fan to associate it with one paired motherboard control in the active profile. The list shows custom names, including [version 2 UTF-8 labels](https://github.com/dranben/karen-hud/blob/main/docs/hwinfo-shared-memory.md).
2. Otherwise, an existing local source can publish `%LOCALAPPDATA%\Prisme\Ventilation\sensors-v1.json`. Replace the example timestamp with current Unix seconds. Use the exact paired sensor identifier for each card. Roles are optional and identify dashboard readings.

```json
{
  "unix_s": 1700000000,
  "cpu_temp_c": 54,
  "fans": [
    {"id": "/lpc/example/fan/0", "role": "cpu", "rpm": 890},
    {"id": "/lpc/example/fan/1", "role": "case", "rpm": 0},
    {"id": "/lpc/example/fan/2", "role": "pump", "rpm": 1750}
  ]
}
```

The file must fit in 64 KiB and contain at most 128 unique fan IDs. Use whole numbers from 0 to 150 °C and 0 to 30,000 RPM. Prisme ignores invalid snapshots and never writes to this file. Pick **Automatic** to return to identifier matching.

## Replay a recorded curve offline

`prisme.exe --replay-cooling` reads one JSON object from standard input and prints a forecast for one channel. It never opens the installed profile, contacts other fan software, starts a sensor or sets a fan speed. The Windows preview and the physical control interlocks are unchanged.

Supply a complete V289 object as `profile`. Use exact identifiers from the selected control, its recorded fan sensor and its assigned curve. For example, this PowerShell fragment uses a local profile copy and synthetic readings. Replace the example identifiers with those in the copy.

```powershell
$trace = @{
    profile = Get-Content -LiteralPath '.\copy.json' -Raw | ConvertFrom-Json -AsHashtable
    control = '/lpc/example/control/0'
    tach = '/lpc/example/fan/0'
    source = '/example/temperature/0'
    initial_percent = 46.667
    samples = @(
        @{ at_ms = 0; temperature_c = 48; rpm = 825 }
        @{ at_ms = 1000; temperature_c = 49; rpm = 839 }
    )
}
$trace | ConvertTo-Json -Depth 100 -Compress | .\prisme.exe --replay-cooling
```

- The input limit is 2 MiB of UTF-8. Supply 1–3,600 samples at one-second intervals. Adjacent intervals may vary by 120 ms. Total drift from the first sample must stay within 240 ms. Temperatures are whole degrees Celsius from 0 to 125. The selected sensor must report 0–30,000 RPM. A missing reading invalidates the trace.
- Use an enabled, visible, automatic channel and a direct, nondecreasing percentage graph ending at 100%. LPC and NVApiWrapper are supported. Recorded LHM GPU or catalogued USB channels also work when the control and tachometer belong to the same exact device, including the USB unit identifier. Use zero offset, the full duty range and no forced overrides. An empty temperature inventory is allowed for replay when the source matches the graph exactly. Custom sources, ambiguous pairs and indirect graphs are rejected. The transfer check still requires a unique recorded temperature sensor.
- Each `predicted_pct[i]` estimates the command one second after `samples[i]`. Only the initial command is supplied. Restarting the replay loses the previous timing state. The engine estimates the initial temperature from the curve, using the warmest point in the stop zone when initially off.
- The model counts rising and falling delays separately. With the limit exception enabled, both counters advance at the cold end. The top endpoint immediately requests 100%. At the stop threshold an idle channel stays idle. A restart uses the configured start percentage for at most three samples while RPM remains zero. The estimate can then rise further. The displayed resolution is 8-bit for LPC and whole percentages for NVApiWrapper and LHM GPU or USB forecasts.
- `zero_rpm_after_positive` counts readings of zero after a positive initial or predicted command. It includes spin-up delays. One tachometer on a group cannot establish the condition of every rotor. Neither that count nor a matching forecast proves physical recovery. The returned mode is `offline`, with `write_access` set to `refused`.

## Simulate a response

On **Cards**, turn on **Simulation** to compare controls at the same fictional temperature (0–120 °C) for 1–120 s. Each card shows the last raw request → estimated final duty, not RPM. For instance, a 35% request can settle at 35% on one control and 0% on another with a 36% stop threshold. A dash means hidden, disabled or unavailable.

Each run starts from the individual draft’s previous duty, not the preceding run. The test temporarily replaces both temperature inputs with a constant, including for Mix and Sync leaders. Manual targets, per-control limits and delays still apply. Turning it off restores the usual readouts. The test inputs are never saved; editing a card still edits its own local draft.

If no profile is available, choose **Simulated example** to try two fictional controls. Prisme keeps the trial in memory. It uses synthetic temperatures and sample calibrations, with no access to personal graphs, live readings, saving or export. **Close** discards the trial. Reload and file import stay available.

On **Cards**, select ▶ on a control or open its name and choose **Simulate**. The left panel shows the selected control, its previous duty, the input temperature and a 1–120 second preview. Turn off **Manual mode** to choose a curve. Blue shows simulated duty on the left axis. Amber shows filtered temperature A in °C on the right axis. The result marked ≈ is a model estimate. **RPM → Live** shows the selected source's report, not a verified tachometer.

Start with **Linear**, set 30 °C and 80 °C for the two temperatures, and set 20% and 90% for the speeds. Choose a fixed input of 80 °C. Under **Response**, set the initial temperature to 30 °C. Under **Sources**, choose **Ramp** and a 1 s average. Halfway through a 20 s run, the raw request is 55%. Delays, start and stop thresholds, offsets and ramp limits can change the resulting duty.

### Curve families

Prisme runs its own one-second simulation and does not predict how a real computer will heat up.

| Mode | What to adjust |
| --- | --- |
| **Auto** | Choose idle and load temperatures, minimum and maximum speed, step, deadband and interval. Below the load zone the speed rises linearly towards the starting duty constrained to the selected range. In the load zone a rising temperature or a value above target raises the request. A stable temperature at target holds it. A falling temperature inside the band lowers the request by half a step after twice the interval. This is an approximation. |
| **Linear** | Interpolate between idle and load. Temperatures outside this range use the corresponding endpoint. |
| **Graph** | Pick an imported point curve or a personal one. **Cards → Add curve** creates a local graph or duplicates a compatible percentage graph. Edit points by dragging or entering numbers. Up to 16 local graphs of 2–48 points each are stored in `%LOCALAPPDATA%\Prisme\courbes-locales-v1.json`. |
| **Mix** | Choose graph A on the left and B under **Sources**. Add optional direct graphs C and D under **Curve**; both use source B. Take the maximum, minimum, mean, sum or A minus the other duties in order. The mean is rounded once, and sums and differences stay within 0–100%. Missing or compound references are not evaluated. This does not import a Mix configuration from a profile. |
| **Trigger** | Set idle and load thresholds and speeds. Crossing a threshold must last through the corresponding response delay. The previous state holds between thresholds. |
| **Flat** | Set one speed independent of temperature. Manual mode remains a separate percentage override. |
| **Sync** | Follow one control’s simulated result each second. Add an absolute or proportional offset before applying the follower’s settings. At 50%, a +10 offset produces 60% in absolute mode and 55% in proportional mode. Loops and chains are unavailable. |

### Inputs and response

- **Sources** offers fixed values, CPU, GPU and their maximum, minimum, mean, sum or CPU minus GPU. A mix requires both readings. A missing or stale sample cannot substitute for zero.
- **Simulate → Sources → Preview .sensor…** tests one explicitly chosen local sample against a copy of the draft, including imported profiles. Use a single temperature-driven curve and Hold, Ramp or Heat spike. The fictional example also allows Mix with a fixed B. Source A in whole Celsius and simulated duty appear in the status bar. The draft, live readings and chart stay unchanged. The file must be local, at most 256 bytes and no more than 3 s old; use a finite Celsius value on the first UTF-8 line. The timestamp describes the file, not the measurement. Nothing is polled, saved, exported or sent to a fan.
- **Hold** keeps the chosen input constant. **Ramp** goes from the initial temperature to that input. **Heat spike** rises towards it and returns to the initial temperature. A one-second spike shows only the peak. With live sensors, these synthetic transitions end or peak at the latest reading.
- **History** replays one recorded sample per simulated second. At least one source must be live. Prisme keeps up to 90 samples in memory. Consecutive captures can be 1–3 real seconds apart; longer gaps, duplicate or missing timestamps, and a latest capture older than 3 seconds make the replay unavailable. A 15 s replay with a 5-reading average needs 19 valid readings. This average counts readings, not elapsed time. Synthetic runs average only samples already generated.
- **Average · Duration** is a separate, preview-only choice in **Sources → Variation** for a recorded source. It uses a whole-second window ending at the latest fresh capture. Every second slot must contain a valid reading. The 90-sample buffer leaves at most 76 s for averaging with a 15 s response, and this choice is unavailable for responses above 90 s. A fitting window can still lack valid data: Prisme refuses incomplete windows rather than filling gaps with zero. The duration slider and the result are temporary; **Cancel** returns to the original draft and saving is unavailable only while the preview is open.
- **Response** controls the initial temperature, temperature offset in degrees or percent, directional hysteresis and delays. The offset follows averaging. Graph and Linear can skip hysteresis and delays at their limits. With Mix, the input that moved furthest since the last accepted request determines the delay. Trigger uses the two directional delays. Auto uses its own interval.
- **Settings** adjusts the controller’s rise and fall rates, offset, limits and starting and stopping thresholds. When a request is below the stop threshold, the simulated duty follows the downward rate above the threshold and drops to zero once it would go below it, regardless of the running minimum.

### Target RPM

Under **Curve**, switch on **Target · RPM**. Flat accepts a single RPM value. Linear, Trigger and Auto use minimum and maximum RPM values. For Auto the step is a percentage of the selected RPM span. A percentage graph maps 0–100% to the selected RPM range. An imported RPM graph already specifies its targets. In Mix each graph is converted to duty before mixing. Sync can use the leader’s estimated RPM as the follower’s target when both calibrations are usable.

Prisme converts targets through the imported calibration or the custom linear range under **RPM**. It skips avoided regions and does not extrapolate or guess between conflicting duties. If no unique conversion is available, check the range or return to percentage mode. The final estimate reflects the simulated duty after limits and ramps. No sweep or sensor pairing is performed on the hardware.

## Save, reopen and export

**Save** stores the selected profile’s simulations in `%LOCALAPPDATA%\Prisme\ventilation-simulations-v1.dpapi`. **Reset** removes one draft. Save again to keep the reset. On reopening, Prisme checks the source profile and all referenced personal graphs. Changes invalidate the saved simulations. Existing version 1 drafts retain their defaults. Measurements and replay samples are never saved with the draft.

An older Prisme build rejects the entire saved-simulations file once any draft in it contains C or D. Before upgrading, close Prisme and keep an untouched copy of the existing DPAPI file, or note that there was no file. To roll back, close Prisme, retain the newer file separately, and put back the matching pre-upgrade copy before reopening the older build on the same Windows account. If there was no earlier file, reopen with a fresh draft store. This does not touch the installed profiles.

Import keeps V289 control settings, calibration and the original JSON. Point lists in percentage mode (`CommandMode` 0) feed the percentage editor. The simulator also accepts numeric temperature/RPM point pairs in mode 1. Other curve formats and custom sensor definitions remain in the imported profile. Select their equivalent Prisme modes and inputs manually. Paths embedded in imported sensor definitions are never opened.

**Export a copy** creates a new private plain-text JSON file under `%LOCALAPPDATA%\Prisme\Ventilation`. It copies only an eligible installed profile that was active at import and is still unchanged. Offline profiles, added files, non-percentage curves and possible indirect dependencies disable export. Every assigned control must be a recognized, visible, enabled, automatically controlled fan with an unambiguous pairing. Pumps and unassigned curves are protected. The editor accepts increases only, with the same temperatures, stops and direction of change. No simulation settings, custom calibrations or personal curves go into that copy. Prisme never activates it.

## What controls the fans during simulation?

**Your fan software remains the owner.** Curves, limits, offsets, Mix (up to four graph leaves), Sync and RPM conversion are previews, not a background controller. Profiles and usable calibration points can be read; arbitrary plug-ins, nested curves, automatic physical pairing, service/tray control and unattended calibration are not implemented.

The Windows [laboratory](../tools/tests/cooling_supervisor_mock.rs) is a separate test target, never linked into the app. Run `cargo test --locked --offline --features cooling-lab --test cooling-supervisor-mock`. The simulated owner can survive the supervisor process dying with an outstanding command. Its exclusive recovery lock outlives the command deadline. A new reservation has a different identity. A simulated sweep measures stopping and restarting separately and cannot publish a draft before verified recovery. This does **not** test loss of the owner, blocked drivers or competing hardware writers.

The single-channel lab owner can run `Pilot::run_guarded` after admitting a client. It rechecks cancellation and the child process before issuing a request, including after sensor reads. It monitors the child, the operator channel, feedback and the original deadline without further calls from the client. The owner waits at most 25 ms between checks. Scheduling and backend calls add latency. On exit, expiry, cancellation or a disconnected operator, it fences the actuator, requests Auto and checks fresh mode, applied duty, temperature and RPM before releasing the grant. The controller can report rotation by inertia even at zero drive. At every manual reading, including between sweep steps, the reported target and measured output must match the last acknowledged request. After reset, measured duty must reach the stricter of 30% and the device floor. The autonomous controller can raise it above the trial ceiling. An unconfirmed return keeps the grant quarantined. Only the laboratory uses this path.
