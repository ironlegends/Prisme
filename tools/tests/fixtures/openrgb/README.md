# OpenRGB SDK 6 fixture evidence

These are synthetic controller descriptions from [OpenRGB 1.1](https://gitlab.com/CalcProgrammer1/OpenRGB/-/tree/8e16de27858cf2be6af54a33ce003df74cb9fd3e). They contain no captured user data. An SDK acknowledgement establishes protocol acceptance. It cannot confirm physical color, firmware persistence or device availability.

Each binary holds successive packet 1 payloads, including their little-endian lengths. The TSV fixture index starts at zero. Controllers share a payload only if their bytes match after removing the length and SDK name. LED slots count the positions OpenRGB addresses, including unused positions on some keyboards and mice.

Run `cargo test --locked --offline --bin prisme -- openrgb::tests::qualified`. The client checks each model in two inventories. The test selects it explicitly and checks the exact RGB values at 50% brightness, controller ID, packet 1050 and acknowledgement. The server rejects any other write.

A separate Windows check passed two packet 1050 payloads through OpenRGB’s `SetColorDescription` and each color handler on the simulated buses. For all 323 configurations (111 peripherals, 191 GPU layouts and 21 Corsair component variants), the output changed from RGB (17, 35, 59) to (211, 149, 109) at the corresponding channel positions. Extra configurations do not count as extra models.

## Graphics cards

The [146 graphics cards](../../../../src/openrgb/graphics.tsv) have distinct detector names and representative PCI identities. Each row cites the registration line under `Controllers/` at the pinned revision. Directory and filename stems are `GigabyteRGBFusionGPUController` for fusion, `GigabyteRGBFusion2GPUController` for fusion2, `MSIGPUController/MSIGPUv2Controller` for msi2 and `ENESMBusController` for ene. Append `Detect.cpp` to the last component for the filename.

Use a memory-only `i2c_smbus_interface` named `Test bus` and the registered address. Supply the device and subsystem IDs to MSI. For ASUS supply the indicated `AUMA0-E6K5-` firmware suffix and one PCIe channel through an in-memory `ENESMBusInterface`. The fixture uses four slots. In the Windows lab all ten lengths from one to ten were also checked for each ASUS row, for 191 descriptors overall. Check the simulated bus for the three RGB components and absence of save commands. Prisme sees SDK metadata. The server does not provide separate PCI ID fields.

## Existing studio devices

`studio_devices.bin` uses the same upstream serializer on simulated transports. In order, the payloads cover the Razer BlackWidow V4 X (French layout), Goliathus Extended, Base Station Chroma, the same keyboard (US layout), Chroma Addressable RGB Controller (six 40-point ports), ASRock Polychrome USB, EVGA RTX 3080 FTW3 Ultra LHR, Vengeance RGB Pro DDR4 at 0x59 and 0x5B, then Govee H61D3. Use local flags and active Direct for the rejected board and lamp too. The lamp response is simulated. No LAN discovery is needed.

Only the first three match the native USB slots. The test compares the keyboard with all six native reports and checks the pad and stand against the calibrated frame. The GPU and RAM retain their separate SDK checks. The US keyboard lacks two positions, the controller transmits 80 slots per port, the board has a different wire format and the lamp exposes only one point. None of these fixtures add models to the count.

## Corsair RAM and fans

The [component table](../../../../src/openrgb/components.tsv) cites `CorsairDRAMController/CorsairDRAMDevices.cpp` and `CorsairICueLinkController/CorsairICueLinkControllerDetect.cpp` under `Controllers/`. The final column gives the simulated slot count.

- Use a simulated device information block with vendor 1B1C, DRAM protocol 4, matching CRC and firmware 0.0.0. All 20 PIDs across six rows gave two payload shapes. Only color blocks 0x31 and, for 12 slots, 0x32 reached the dummy bus. The lengths and CRC matched. Exclude Vengeance RGB RS. The upstream first block requires 32 bytes while its six-slot packet occupies 20.
- On the simulated iCUE LINK HID endpoint, report types 02, 01, 0F and 03, model 00 and placeholder IDs. The upstream controller reports LX RGB, QX RGB, RX RGB and RX RGB MAX zones. Its update sent the expected 68 RGB triplets to the color endpoint 0x22. Count the hub once.

## USB peripherals

[111 models](peripherals.tsv) use the existing Direct interface. Rows refer to HID registration lines under `Controllers/` at the revision above. For ASUS use `AsusAuraUSBController/AsusAuraUSBControllerDetect.cpp`. For Corsair use `CorsairPeripheralController/CorsairPeripheralControllerDetect.cpp`. For Logitech, Nollie, Razer and SteelSeries use `<Brand>Controller/<Brand>ControllerDetect.cpp`.

To reproduce the inputs, build the corresponding upstream controller classes and `RGBController.cpp` with MSVC and in-memory HID functions. Pass the detector name and IDs. Use an empty serial, a test HID path and zeroed replies. For Corsair's firmware response provide the registered PID, device class and ANSI layout. For Nollie use 43 slots on 1CH and 3, 0, 22, 0, 0, 0, 0, 5 on 8CH. Set the local flag and the existing Direct index in memory. Serialize via `GetDeviceDescriptionData` at version 6. No detector, physical device or HID library is required.

Separately, the upstream color handler sent RGB (17, 35, 59) through the simulated transport for each retained row. The ASUS ROG Strix Scope II 96 RX Wireless USB returned no slots in this setup and is excluded. The [Rival 5 driver](https://gitlab.com/CalcProgrammer1/OpenRGB/-/blob/8e16de27858cf2be6af54a33ce003df74cb9fd3e/Controllers/SteelSeriesController/SteelSeriesRival5Controller/RGBController_SteelSeriesRival5.cpp#L152) reports automatic persistence even without a mode flag. Prisme skips it.
