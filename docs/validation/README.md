# Validation scope

The [compatibility table](../COMPATIBILITY.md) separates physical trials from simulated controller tests. A matching device ID establishes a candidate model. A successful SDK reply confirms a protocol exchange. Neither measures visible color or physical speed. Follow the [offline checks](../BUILD.md#check-everything-without-hardware) to verify the current sources.

## Processor and memory while the lights follow a video

On December 23, 2026, the Prisme 0.7.0 owner build and SignalRGB 2.5.86 drove eight devices on one PC. Both ran six times with the same 49.44-second clip at full brightness. The sequence was three Prisme runs, six SignalRGB runs and three Prisme runs. Prisme sampled the screen at 20 frames per second. CPU is a share of 20 logical processors.

| Measurement | Prisme with OpenRGB and its cooling worker | SignalRGB with helpers |
| --- | --- | --- |
| Median CPU (range) | 0.70% (0.61–0.80) | 2.81% (2.67–2.96) |
| Median 3D engine use (range) | 0.92% (0.89–0.94) | 3.85% (3.77–3.86) |
| Median resident memory (range) | 130 MiB (104–157) | 766 MiB (740–767) |

A later 0.7.0 build reduced retained memory after opening Cooling. Six further Prisme runs measured 106 MiB median (104–107). Three started immediately and three followed 30 seconds on Cooling. The comparison uses the upper value of 107 MiB against the previous SignalRGB median. SignalRGB was not measured again. Monitoring, imported cooling profiles and the phone app stayed closed.

Summing resident memory can double-count shared pages. The measurements cover one machine, without a game or a power meter. These are historical figures for 0.7.0. They cannot predict performance on 0.8.2. The [offline fixtures](../../proof/README.md) cover earlier releases and cannot reproduce these 0.7.0 figures.

## Earlier hardware and network observations

Earlier builds recorded successful USB updates and LAN replies from a Govee H61D3. Native screen sync was observed on one graphics card and two RAM modules on a single PC. These observations apply only to the [listed connections](../COMPATIBILITY.md#8-models-with-earlier-hardware-tests). They do not establish brightness, latency or HDR accuracy. See [simulated OpenRGB comparisons](../OPENRGB-QUALIFICATION.md).

During playback with a separate OpenRGB module, the 0.6.1 counters recorded 4,852 writes compared with 5,874 on 0.6.0. The offscreen replay matched 23,808 RGB values. In a separate [0.6.1 network sample](../../proof/video-06/0.6.1/network.json), 239 polls over 120 seconds found both processes and no open sockets. A snapshot can miss short connections. These measurements predate phone access.

[Run the checks](../BUILD.md) · [Studio guide](../README.md)
