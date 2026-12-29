# Network lighting

In **Devices → LAN**, pair a Govee light or set up as many as four WLED or DDP receivers. Every output starts off. Prisme needs no cloud account, key, lighting server or USB controller.

## Use a Govee light

1. Enable **LAN Control** for the light in Govee Home. Check the [official guide](https://app-h5.govee.com/user-manual/wlan-guide) and close Govee Desktop. Use a trusted Ethernet or Wi-Fi network.
2. With Govee sync stopped, select **Devices → LAN → Govee · Refresh**. Prisme sends two local discovery requests. No lamp is selected, even if only one answers.
3. Open **Choose a device**. Check the SKU and private IPv4 address against your light. The short code distinguishes replies. Confirm the association for this session. To change devices, stop sync and select another lamp or **Remove**. One Govee lamp can be paired at a time. A changed address or network requires a fresh choice.
4. Choose a layout below or keep **Auto**. Return to **Devices**, choose the output mode, then **Sync**. Check the device again before allowing Prisme to turn it on. **Off** excludes it from sync. An authorized phone can also control the paired light, including power and brightness. It cannot choose a different device.

**Solid** uses one average color from the composed scene or from the mapped regions when a layout is available.

#### Choose a layout without Govee Desktop

After pairing a model from the LAN list, stop sync and open **Devices → LAN**. Select the layout below the lamp picker. Check the device and layout in the confirmation. Go back to **Devices** to place or paint the regions. Changing the layout leaves the output off. The choice lasts for this session.

| Layout | Mode in Devices | What the light receives |
| --- | --- | --- |
| Auto | Solid or Zones | Uses the matching Desktop layout when available. Without a layout, a color light takes one scene color. |
| 1, 2, 3, 4, 6, 8, 10 or 12 · Average | Solid | One color from the equally weighted regions. Choose one region to follow a particular screen area. |
| A count · Zones | Zones | Separate colors for a [listed group count](COMPATIBILITY.md#local-segments-without-desktop). Choose only a count that matches the unit. |

For H7012 and H7013, explicitly select **Average · Brightness**. These warm-white lights receive one brightness value at most twice per second, from 1% up to the starting level. Stop restores that level while the identity is valid. Black uses the 1% minimum. Use the power control to turn the light off.

The `ptReal` extension sends up to [12 segment commands per packet](https://github.com/Galorhallen/govee-local-api/pull/378), at most five packets per second. Larger layouts update in two passes. The H70C4 and H6076 use separate packets for each group, at least 50 ms apart, to accommodate firmware that can drop grouped commands. Some firmware can ignore commands or fade slowly. Stop restores the initial solid color. The H6076 starts at the bottom. The H70C4 also offers a 200-point B0 stream capped at 20 updates per second. Multiple points can share a screen cell.

#### Map the screen to several segments

1. In Govee Desktop, set up [Movie-Watching/Gaming DreamView](https://desktop.govee.com/user-manual/user-guide). Map each segment to a screen area in one active group with one template. Close Govee Desktop before starting Prisme.
2. Pair the same device in Prisme. Choose **Zones** instead of **Solid**. The number comes from the matching Desktop layout or a [local backup](IMPORT-SIGNALRGB.md). Use the segment menu to place a segment or edit its color. The canvas shows up to ten numbered shortcuts at a time.
3. Confirm **Sync**. If zones are unavailable, check the SKU, LAN setting, group and complete mapping. A uniform response or a dark strip can indicate incompatible firmware. Stop sync and use **Solid** on supported LAN lights.

Prisme checks the model and device fingerprint together. The layout must map each segment exactly once onto a valid rectangle of the 12 × 9 grid. Multiple segments may share a rectangle. Profiles without a model are accepted only for the original ten-zone H61D3. Changing the length of a strip requires a fresh layout. No profile grants permission to send.

The zone stream uses an extension outside the public LAN API. A listing for Music DreamView alone, RGBIC branding or the number of physical LEDs does not establish support. The 17 Desktop-only models require the matching local layout even for a single color.

Prisme checks the selected SKU, device fingerprint, sender address and local route again before control. It queries power, brightness and color. Solid RGB and `ptReal` require an initial color that can be restored. Solid RGB sends at most five color updates per second, suppressing repeats for up to five seconds. A reported manual power-off takes priority. The H6022 can stop answering power queries during zone sync. Prisme still checks its identity every five seconds, but may miss a manual power-off. Stop sync before switching it off. Losing identity stops writes, including restoration. Other outputs can continue. UDP can lose commands, so verify the light after a disconnect. A previous effect may need to be reapplied in Govee Home.

See the [Govee compatibility matrix](COMPATIBILITY.md#govee-lan) for model coverage, protocol limits and earlier hardware evidence.

## Connect a WLED or DDP strip

1. On a trusted LAN, check the controller’s private IPv4 address and the number of RGB LEDs it drives. Give the controller a stable address. Make sure no other lighting app is driving it.
2. Pick a row and select **WLED** or **DDP**. Type the IPv4 address and the LED count. Each row needs its own address.
3. Select **Center** for a horizontal sample through the middle of the scene, **Outline** for the perimeter starting at the top left and running clockwise, or **Solid** for the average of the whole scene. **Reverse direction** reverses the sampled sequence.
4. Choose **Enable** and verify the destination, UDP port and LED count before confirming. Repeat for each controller. Changing scenes or minimizing the window keeps an active output running.
5. Use **Stop** on the row to edit it or **LAN · Stop** to stop all network rows. **Pause** stops every output. Re-enabling a row requires another confirmation.

Prisme samples the composed, smoothed 160 × 100 preview and applies the player’s brightness. Local device calibration, painted LEDs and the Govee map do not change these samples. The controller may also apply its own brightness and color settings.

## Supported receivers

| Selector | Receiver configuration | Datagram |
| --- | --- | --- |
| WLED | Enable UDP realtime input on port 21324. Use 1–490 RGB LEDs. | One [DRGB frame](https://kno.wled.ge/interfaces/udp-realtime/) with a two-second timeout, followed by RGB triplets. |
| DDP | Use an RGB24 receiver with [DDP unicast on UDP 4048](https://manual.falconplayer.com/066-appendix-protocols/). Use 1–480 RGB LEDs and start at the first channel. | One [DDP v1 display packet](https://www.3waylabs.com/ddp/) with Push, sequence disabled, type 0x0B, display 1, byte offset zero and a big-endian byte count. |

Neither mode sends a power command. A controller may light up when it receives colors. WLED normally exits realtime mode two seconds after the last packet. A DDP receiver may keep the last colors. Prisme sends no final blackout and cannot restore the previous scene or power state.

**UDP sent, delivery unconfirmed** means Windows accepted a datagram. Check the strip itself to confirm delivery. No device discovery, status request or acknowledgement is part of either stream.

## WLED and DDP privacy and limits

- Addresses stay in the running app. Profiles, imports and rules cannot create, persist or start these outputs. These two protocols never scan or resolve a hostname.
- Colors can reveal details of the current screen or effect. The datagrams contain protocol headers and sampled RGB values only. UDP is unencrypted and does not authenticate the receiver. Verify the address again if the device or network changes.
- Prisme accepts only numeric private IPv4 addresses on a directly attached Ethernet or Wi-Fi subnet. It checks the Windows [route](https://learn.microsoft.com/en-us/windows/win32/api/netioapi/nf-netioapi-getbestroute2), source prefix and [physical adapter](https://learn.microsoft.com/en-us/windows/win32/api/netioapi/ns-netioapi-mib_if_row2) before sending. It refuses gateways for off-link routes, tunnels, virtual or unidentified adapters, network and broadcast addresses, local loopback and multicast. A network bridge or an adapter that Windows cannot identify may prevent use even on a private LAN.
- Each confirmed output has its own source-bound, [interface-bound](https://learn.microsoft.com/en-us/windows/win32/winsock/ipproto-ip-socket-options) UDP socket with a hop limit of one. A change in the selected route, source address, prefix, adapter or reported network identity stops that row. The protocol does not detect a device replacement at the same IP address.
- Each worker has one pending frame at most. The studio submits at most one new sample every 67 ms per row. It skips old or repeated timestamps. A preview older than 750 ms is ineligible. A modal dialog interrupts submission, and 12 seconds without a successful send ends the connection. Prisme checks that deadline again after resolving the route. A detected lock, display shutdown or suspend revokes authorization. Pausing and quitting also end the session.
- If a row stops, verify the local address, network, display and scene before enabling it again. Other rows can keep running after an individual route or send failure.

## Opt-in mobile Studio without outputs

On a Windows build with `mobile-trust-router`, the explicit local launch option
`--mobile-trust-studio https://…` exposes **Settings → Trusted phones → Arm Studio**.
This mode edits the real in-memory Studio RGB controls, not the isolated preview.
Outputs must be stopped: a phone cannot start a device, open a private source or
change fan settings. Preview enrollments cannot authorize this mode: use its
separate owner-approved passkey enrollment and choose read-only or RGB edits.

Closing the trust panel, losing the unlocked desktop, Stop and revocation still
end access. The listener is loopback-only; nothing here sets up or changes a
private proxy. A Studio receipt is not a physical LED confirmation.

## Validation

The offline Rust tests cover packet bytes, limits, sampling, synthetic Windows routes, concurrent loopback receivers, stale and revoked frames, failures and shutdown. The isolated Windows test is `tools/tests/windows/test_lan06.py` with the `studio-lab` executable. Both test builds block real output. The tests do not establish physical controller compatibility, actual light output or sleep behavior on a specific PC.
