# Compatibility and limits

This table describes what the Windows package supports. It does not claim parity with SignalRGB or dedicated fan software. See [validation results](validation/README.md) for the difference between a supported format, a simulated test and a device test.

| Area | Available in Prisme | Remaining limits |
| --- | --- | --- |
| [Cooling](COOLING.md) | Read format 289 fan profiles and simulate seven curve families, RPM targets and history replay. A qualified worker supports six outputs, three curves, manual mode and PC calibration. | Physical control works on very few PC setups for now; physical tests cover one ASRock Z690-C/ac and RTX 3080 setup. A matching model alone grants no control. The supervised single-fan paths have simulation coverage only. Some imported curves require manual recreation. |
| [Monitoring](MONITORING.md) | Four pages of cards, up to 24 hours of history, the application that uses the most processor, memory or graphics, visual alerts and optional HWiNFO SM2 or local readings. An approved phone reads the same values. | Missing sensors stay blank. Windows does not say which application causes a temperature or a power draw. |
| [Profiles](IMPORT-SIGNALRGB.md) | Compare SignalRGB settings by field. Keep up to 16 named copies, 32 placement layouts and separate [local snapshots](SNAPSHOTS.md). | Switch the active layout to import another one. Reference fields are not applied. Check each physical strip. Snapshots depend on the Windows account. |
| [Interface and color](INTERFACE.md) | Per-zone screen selection and delay, 160 × 100 and 320 × 200 sampling, adaptive quality, LED painting and calibration, [23 languages](LANGUAGES.md). | Extra screens require local confirmation. HDR precision depends on the capture path. Protected playback and mixed scaling can affect results. No full-screen desktop mirror. |
| [Effects](EFFECTS.md) and [macros](MACROS.md) | 250 built-in scenes, eight layers, editable curves, [audio bands](AUDIO.md) and [effect packs](PACKS.md). Rules with nine triggers, up to 32 steps, conditions and counters, edited on the PC or on an approved phone. Light rules keep running while the PC is locked or its screen is off. | Game effects and LCD screens are in development. No marketplace, executable plug-ins or proprietary effect playback. Import Prisme lighting rules or recreate them manually. Only the names of empty SignalRGB layers transfer. |
| [Network lighting](NETWORK.md) | One explicitly paired [Govee LAN light](#govee-lan) and up to four WLED or DDP receivers. | Only the H61D3 has earlier physical LAN evidence. WLED and DDP use simulated receivers. |
| [Local control](API.md) | Commands, Windows named pipe and six optional MCP tools over standard input and output. | Session permission required for control. No cloud service. [iPhone control](README.md#connect-an-iphone) requires a private Tailscale route and local approval. |

## Device support

The tables cover **572 compatible models** and 17 additional unconfirmed Govee Desktop models. Eight have earlier physical tests on specific connections. Of the 572, the remaining 564 have simulation coverage only (264 OpenRGB and 300 additional Govee LAN SKUs). The 17 other candidates also have simulation coverage, not confirmed device support. Each model counts once, even with multiple modules, layouts or connections. WLED and DDP are protocols and add no models.

A card in **Devices** can appear without connected hardware. For native USB, Prisme checks the device IDs, the required HID interfaces and the enabled layout zones. For [OpenRGB](OPENRGB.md#use-a-local-sdk-server), it checks what the local server reports. An unlisted USB device may qualify for Direct without having been tested here.

### 264 models qualified with simulated hardware

These tests simulate what OpenRGB 1.1 reports over SDK 6. They verify selection, a second inventory, the exact color packet and the server reply. They cannot establish whether OpenRGB will detect your hardware or how it will display the colors.

| Model list and hardware IDs | Count | Scope |
| --- | ---: | --- |
| [Graphics cards](../src/openrgb/graphics.tsv) | 146 | 110 Gigabyte, 31 MSI and 5 ASUS. One to ten slots depending on controller and firmware. |
| [Corsair components](../src/openrgb/components.tsv) | 7 | Six DRAM models and one iCUE LINK System Hub. LX, QX, RX and RX MAX fan zones count as one hub. Lighting only. |
| [USB peripherals](../tools/tests/fixtures/openrgb/peripherals.tsv) | 111 | 48 keyboards, 48 mice, 9 headsets, 4 mats and 2 Nollie strip controllers. ASUS, Corsair, Logitech, Razer, SteelSeries and Nollie. |

The [fixture notes](../tools/tests/fixtures/openrgb/README.md) link each model to a detector. The [portable kit](OPENRGB.md#use-a-local-sdk-server) excludes the iCUE LINK hub and ten Apex keyboards. Those need a separately started local server. See [Direct setup](OPENRGB.md#select-additional-direct-devices) for selection limits.

### Govee LAN

[Pair one device](NETWORK.md#use-a-govee-light) at a time. The [LAN guide](https://app-h5.govee.com/user-manual/wlan-guide) lists 301 SKUs. [Govee Desktop](https://desktop.govee.com/dreamview/devices) lists 142 for screen DreamView. The catalogs overlap on 125 SKUs, for **318 distinct candidates** as of December 29, 2026. Only the [H61D3](validation/README.md#earlier-hardware-and-network-observations) has earlier Prisme hardware evidence. The new pairing and variable-length streams have simulation coverage only.

| Catalog | Count | Prisme behavior |
| --- | ---: | --- |
| LAN only | 176 | 32 have a local segment profile below. The other 144 use a single output, including two warm-white strings. |
| Both | 125 | Single color or separate segments with a matching DreamView layout. |
| Desktop only | 17 | Requires a real LAN discovery reply and matching LAN-enabled layout before any control. Actual device support is unconfirmed. |

All **301 LAN models** can average several screen regions. **157** have a candidate path for independent colors (125 Desktop, 32 additional). The 17 Desktop-only candidates bring that total to **174 of 318**. These totals describe software coverage. A real device must still answer locally and accept the selected commands.

#### Local segments without Desktop

Choose the [session layout](NETWORK.md#choose-a-layout-without-govee-desktop) that matches the installed light. These counts are local control groups. LED counts and product lengths can differ. Prisme uses the [community LAN capability table](https://github.com/Galorhallen/govee-local-api/blob/848e59152826ef30a97a0491ca64f88d6b9c99b7/src/govee_local_api/light_capabilities.py) for 31 references. For the [H805A](https://github.com/Galorhallen/govee-local-api/pull/445), only six groups on a 24-light string have public test evidence.

| Addressable groups via `ptReal` | Models |
| ---: | --- |
| 5 | H612F |
| 6 | H7062, H805A |
| 7 | H6076 |
| 8 | H7056 |
| 9 | H705D, H805C |
| 10 | H612C, H70C4, H70C5, H70C7, H70D1, H70D2, H80C5 |
| 12 | H3A53, H6087, H610A, H6167 |
| 13 | H60A1 |
| 14 | H6671, H80A1 |
| 15 | H616D, H618A, H618C, H618E, H618F, H7039, H705F, H802A |
| 16 | H706B |
| 20 | H612D |
| 21 | H705E |

Independent reports include [H6076](https://github.com/orgs/home-assistant/discussions/5120), [H610A](https://github.com/Galorhallen/govee-local-api/pull/408), [H7056](https://github.com/Galorhallen/govee-local-api/pull/417), [H706B](https://github.com/Galorhallen/govee-local-api/pull/403) and [H3A53](https://github.com/Galorhallen/govee-local-api/pull/423). The [H705E report](https://github.com/Galorhallen/govee-local-api/pull/394) confirms the last group over LAN. The [H70C4](https://github.com/damient/govee-toolkit/blob/ca8ad97105583218ac447952b6ce7da6205877c9/devices/H70C4.yaml) also offers **200 points over B0** based on a third-party test of a 20 m string. The 10-group and 200-point choices count as one model.

The remaining 144 are the [LAN list](../src/govee/models.txt) minus the two tables of segment candidates. Of these, 142 use one RGB output when the initial color can be read. For [H6093](https://github.com/Galorhallen/govee-local-api/pull/444), a LAN test on firmware 1.00.16 found RGB support despite the older table. [Other firmware](https://github.com/wez/govee2mqtt/issues/457) can omit the address required for pairing. The [H7012 and H7013](https://us.govee.com/blogs/news/govee-outdoor-string-lights-add-beauty-and-security-for-your-front-porch-rooftop-patio-or-backyard) are warm-white lights. They use one brightness value. A cloud capability, an effect or a related SKU is insufficient evidence of local segment control.

#### Screen DreamView by model

**Bold** SKUs appear only in the Desktop catalog. These are software candidates. A catalog entry gives no segment count and cannot establish firmware support for the local stream.

| Product family | SKU |
| --- | --- |
| RGBIC Strip Lights | H1A42, H1A43, H1A44, H1A45, H1AA2, H1AA5, H1AB1, H1AB2, H1AB3, H60B3, H618G, H61B8, H61B9, H61D2, H61D4, H61D6, H61E5, H61E6, **H80B5**, R60B3, R618D |
| Pendant Light | H1141, H60C1 |
| String Lights | H3010, H3011, H3012, H3013, H30D0, H30D1, H7025, H7026, H7027, H702A, H702B, H702C, H7030, H7045, H7046, H8025, H8026 |
| Wall Lights | H6038, H6039, H6061, H6062, H6063, H6065, H6066, H6067, H6069, H606A, H6088, H608A, **H608B**, **H608C**, **H608D**, H60A4, H70B1, H70BC, H8069, **H808A**, H80A4 |
| Ceiling Light | H1232, **H1250**, H1252, H1270, H12D0, R1250 |
| Projector Light | H7073 |
| PC Backlights | **H6608**, **H6609** |
| Table Lamps | **H1741**, H1771, H6020, H6022, H6042, H6043, H6046, H6047, H6048, H6056, H8022, H8048, **R1741** |
| Strip Lights | H619A, H619B, H619C, H619D, H619E, H619Z, H61A0, H61A1, H61A2, H61A3, H61A5, H61B3, **H61B5**, H61B6, H61BA, H61BC, H61BE, H61C2, H61C3, H61C5, H61D3, H61D5, H61E0, H61E1, H61F2, H61F5, H61F6, **H6640**, **H6641** |
| Floor Lamps | H1630, H16B0, H16C0, H6072, **H6079**, H607C, H60B0, H60B1, H60B2, **H8072**, H807C, R1630, **R16D0** |
| Landscape Lighting | H3200, **H3351**, H3401, H3700, H3751, H7057, H7058, H7072, H7076, H7093, H7094, H8057, H8066 |
| Ceiling Fan Light | H1310, H1370, R1310 |
| Monitor lights | H2800 |

#### What the zone counts mean

The [Desktop guide](https://desktop.govee.com/user-manual/user-guide) describes screen mapping. Prisme reads the paired unit’s mapping and checks the count before sending [B0 color frames](https://github.com/damient/govee-toolkit/blob/ca8ad97105583218ac447952b6ce7da6205877c9/docs/protocol/lan.md). The public LAN guide does not specify this extension. B4 frames, Bluetooth and cloud segment commands are outside this implementation.

| Model | Evidence for one configuration | Prisme limit |
| --- | --- | --- |
| H61D3 | Earlier Prisme test | Exactly 10 |
| [H7057](https://github.com/damient/govee-toolkit/blob/main/devices/H7057.yaml) | Third-party test of four floodlights | Up to 4 |
| [H6056](https://github.com/damient/govee-toolkit/blob/main/devices/H6056.yaml) | Third-party test of two bars | Up to 12 |
| [H61F2](https://github.com/damient/govee-toolkit/blob/main/devices/H61F2.yaml) | Third-party test of a 2 m strip | Up to 20 |
| [H61A0](https://github.com/damient/govee-toolkit/blob/main/devices/H61A0.yaml) | Third-party test of a 3 m strip | Up to 42 |
| [H6022](https://github.com/damient/govee-toolkit/blob/main/devices/H6022.yaml) | Third-party test of a 12 × 11 grid | Up to 132. At most 3 updates/s above 12 zones and 25 otherwise. [Power status](NETWORK.md#map-the-screen-to-several-segments) can be unavailable during streaming. |
| Other listed screen models | Synthetic mappings only in Prisme | 2–255 in the packet format. Actual counts depend on the local layout and firmware. |

Lengths and firmware can vary within a model. The limits above are conservative software limits.

The [loopback tests](../src/govee/tests.rs) use synthetic discovery and layout data. They check identity, length, order, checksum, duplicate suppression and restoration. No real lights are needed. The app reads [LAN](../src/govee/models.txt) and [DreamView](../src/govee/dreamview.txt) lists compiled into the binary. To refresh them, deduplicate the [Canadian LAN feed](https://app2.govee.com/bff-app/v1/user/guide/device/info?market=CA) by `data.categoryList[].nodeSku` and the [Desktop feed](https://app2.govee.com/bff-app/v1/razer/categories) by `data[].products[].sku` where both `supportFeast` and `supportRazer` equal 1. Recheck counts and run `cargo test --locked --offline -- govee:: lan:: runtime:: ui::devices::`.

### 8 models with earlier hardware tests

The [USB runs](validation/README.md#earlier-hardware-and-network-observations) recorded successful updates and the [Govee test](validation/README.md#earlier-hardware-and-network-observations) recorded LAN replies. The owner saw the graphics card and both RAM modules follow the screen through their native drivers. These tests cover only the connections below. Some headers may be unused.

The [earlier OpenRGB runs](validation/README.md#earlier-hardware-and-network-observations) used an earlier module unavailable in this package for the card and RAM. The [current SDK comparisons](OPENRGB-QUALIFICATION.md) used simulated hardware, including the three Razer devices with matching studio layouts.

| Connection | Supported device | Mapping |
| --- | --- | --- |
| USB | Razer BlackWidow V4 X | 112 points on six rows |
| USB | Razer Goliathus Extended Chroma | One color |
| USB | Razer Base Station Chroma | 15 points |
| USB | Razer Chroma Addressable RGB Controller | Six 40-point channels with a compatible layout |
| USB | ASRock Z690-C/ac | Three 40-point channels and one 12 V output |
| [NVIDIA driver](OPENRGB.md#light-the-graphics-card) | EVGA GeForce RTX 3080 FTW3 Ultra LHR | Four zones including an optional header, without OpenRGB or a Windows permission. Native sync confirmed on one card, except the header. |
| [SMBus](OPENRGB.md#light-the-ram) | Corsair Vengeance RGB Pro DDR4 on an ASRock Z690-C/ac | Two modules with ten points each. Requires PawnIO, one of its modules and a Windows prompt each time Prisme opens. Native sync confirmed on one PC. That trial did not cover extended use or wake from sleep. |
| LAN | Govee Neon Rope Light H61D3 | Ten regions mapped to a 12 × 9 grid or one averaged color |

[WLED DRGB and DDP RGB24](NETWORK.md) support up to 490 and 480 points per destination respectively. Simulated receivers establish protocol support only. No receiver models are counted.

A compatible keyboard, mat or stand can work without a SignalRGB profile. Header mappings need a supported layout. Loopback audio requires permission. Preview remains available without attached lighting hardware.

[Back to the guide](README.md) · [Data and privacy](PRIVACY.md) · [Earlier project comparison](ALTERNATIVES.md)
