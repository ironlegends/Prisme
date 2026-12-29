# OpenRGB on Windows

This comparison covers 272 models in the [compatibility matrix](COMPATIBILITY.md#device-support), before the additional Govee LAN simulations. The extra SDK routes below add no models. Eight have earlier physical tests on the connections listed there. The other 264 passed simulated-controller tests. No new physical tests were run.

## What the PC can hand over

Windows reported one of each USB and PCI ID below, the Z690-C/ac and two Corsair CMW modules. Windows inventory cannot establish a lighting layout. The LAN light comes from earlier records. We sent no discovery traffic to it.

We compared the [SDK 6 fixtures](../tools/tests/fixtures/openrgb/README.md#existing-studio-devices) with the Rust outputs. OpenRGB 1.1 controllers ran against in-memory transports. A successful SDK reply confirms that the server accepted the command. It cannot establish what a lamp displayed.

| Device and observed identity | Result and recommended route |
| --- | --- |
| BlackWidow V4 X · 1532:0293 | **Layout · Prisme** on the 6 × 22 ISO fixture. All six color reports matched the 112 native positions. ANSI and unknown layouts lacked positions 79 and 90. Use the general Direct mappings for those layouts. |
| Goliathus Extended · 1532:0C02 | **Layout · Prisme** preserved the single color. |
| Base Station Chroma · 1532:0F08 | **Layout · Prisme** preserved all 15 colors in order. The stand and mat use a different USB transaction byte. |
| Chroma Addressable · 1532:0F1F | Keep native. [OpenRGB](https://gitlab.com/CalcProgrammer1/OpenRGB/-/blob/8e16de27858cf2be6af54a33ce003df74cb9fd3e/Controllers/RazerController/RazerController/RGBController_RazerAddressable.cpp#L249) builds 80 slots per channel even with a shorter layout. Prisme uses six channels of 40. |
| ASRock Z690-C/ac · 26CE:01A2 | Keep native. OpenRGB writes a header setting during initialization. Its simulated Direct path emitted 17 GRB reports with contiguous offsets. Rust used 16 RGB reports and an 80-slot stride. |
| EVGA RTX 3080 FTW3 Ultra LHR · 10DE:2216 / 3842:4897 | The dedicated SDK mapping preserved four zones and sparse labels. Keep native identity checks. SDK descriptions were identical after a bad firmware signature. Direct inherited the initial brightness. |
| Vengeance RGB Pro DDR4 · two modules | The dedicated SDK mapping preserved the ten colors and CRC per module. Prefer the native helper with separate Windows approval. The upstream constructor issued writes before identification. A bad CRC produced the same description and a failed block triggered 13 fallback writes. |
| Govee H61D3 · historical | Keep native LAN. The SDK fixture exposed one color and switching modes forced power on. This unit used ten regions. |

For the three Razer Studio mappings Prisme only sends packet 1050. Explicit mode selection in the simulated driver reset brightness to 255. Its color path also sent an effect command every frame. Check persistence and transaction acceptance on hardware before changing the preferred route.

## Launch and ownership

The [portable launcher](OPENRGB.md#use-a-local-sdk-server) can enable up to 252 named detectors. Detector count differs from model count. One Corsair detector covers several memory models. [iCUE LINK](https://gitlab.com/CalcProgrammer1/OpenRGB/-/blob/8e16de27858cf2be6af54a33ce003df74cb9fd3e/Controllers/CorsairICueLinkController/CorsairICueLinkController.cpp#L32) and ten [Apex keyboards](https://gitlab.com/CalcProgrammer1/OpenRGB/-/blob/8e16de27858cf2be6af54a33ce003df74cb9fd3e/Controllers/SteelSeriesController/SteelSeriesApexController/SteelSeriesApexController.cpp#L78) need driver cleanup that terminating a child cannot guarantee. They remain available through an independently managed local server.

The filter limits device detectors. [Bus enumeration](https://gitlab.com/CalcProgrammer1/OpenRGB/-/blob/8e16de27858cf2be6af54a33ce003df74cb9fd3e/DetectionManager.cpp#L810) can still occur. Detection alone can change lights. Starting the server and enabling sync require separate decisions. Stop sync and the owning server before switching to a native route. Never run both routes on one device.

Prisme talks to a separate [OpenRGB](https://openrgb.org/releases.html) process through its [public SDK](https://openrgb.org/sdk.html). The test kit and controller probes stay outside Prisme. No upstream code, drivers or kit binaries ship in this change. The [OpenRGB license](https://gitlab.com/CalcProgrammer1/OpenRGB/-/blob/8e16de27858cf2be6af54a33ce003df74cb9fd3e/LICENSE) and the licenses of the kit components apply separately.

## Local measurements

On 25 December 2026, Windows x64, 20 logical processors, release build with `studio-lab`. The official 1.1 x64 kit ran on an isolated desktop with `--nodetect` and only the Razer group selected. No sensor, HID or bus timing is implied.

| Idle process | Duration | CPU across all processors | Median private memory | Median working set |
| --- | ---: | ---: | ---: | ---: |
| Prisme alone | 20 s | 0.52% | 25.4 MiB | 50.5 MiB |
| Prisme with server | 30 s | 0.50% | 26.1 MiB | 47.3 MiB |
| OpenRGB child | 30 s | Below timer resolution | 5.8 MiB | 23.7 MiB |

We sampled memory every 250 ms and divided process CPU time by elapsed time and processor count. Short idle samples cannot establish sustained load or a CPU saving.

- All 12 approved launches reached a valid empty inventory on 127.0.0.1:6742. From launching Prisme to completing the first SDK inventory check, the median was 279 ms and the maximum was 436 ms. Both tokens were non-elevated. The child stayed hidden, exited with Prisme and released the port each time. Revocation prevented the next start.
- On one connection, 1,000 empty inventory requests including acknowledgement took 77.5 µs median and 144.5 µs at the 95th percentile.
- On 26 December we repeated the checks on a later test build. All 12 launches and exits passed again. The first inventory completed in 301 ms median and 359 ms maximum. Another 1,000 requests took 120.1 µs median and 154.5 µs at the 95th percentile.
- A separate release harness fed 900 changing frames at 30 Hz to the three Razer layouts. Rust packet generation alone took 9.2 µs median and 16.4 µs at the 95th percentile. Mapping and sending to an in-process loopback peer took 288.4 and 390.4 µs respectively. It checked all 2,700 commands, including RGB bytes and empty keys. The harness including the peer used 0.12% CPU and 2.15 MiB median private memory. Native encoding used 2.09 MiB and CPU below timer resolution.
- With a 90 ms delay per group of three replies, the worker delivered 101 of 300 frames, replaced 199 pending frames and delivered the final frame. No mixed or out-of-order frames arrived.
- In 25 calls per simulated OpenRGB controller, the median and 95th percentile were 50.0 and 94.9 ms for the keyboard, 19.6 and 25.3 ms for the mat and 14.0 and 28.1 ms for the stand. These include driver sleeps and scheduling. The keyboard alone exceeded the 33 ms frame budget. Keep the native fallback.

## Physical qualification still needed

1. On an approved bench, record firmware, layout, previous lighting and power state. Leave cooling independent. Close all other writers. Keep a native baseline for each device.
2. Start with one group and sync off. Observe detection side effects. Check the local listener, effective user and absence of an unexpected prompt. Decline unexpected elevation. Keep PawnIO authorization separate.
3. Select one device. Compare dim primary colors, single-position markers, blank keys, brightness, actual frame cadence and visible latency. Measure idle and active CPU and memory again with detection enabled.
4. Check lock, wake, disconnect, a changed inventory, conflicting software and Stop. Verify port release, previous lighting and absence of saved effects. Stop on unexpected writes or incomplete restoration. Verify the native route separately before changing any default.
