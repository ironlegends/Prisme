# Lighting and layout

## Choose the screen

Click **Screen source** in the bottom bar, next to brightness. Choose a monitor by position and resolution. Monitor 1 is the primary display. The picker selects **Screen ambience**. It changes the main source, leaving pinned zones on their assigned screens.

![Screen source picker with two monitors and their relative positions](images/picker.png)

The small preview shows a reduced image. Blur and smoothing affect LED colors. Your Windows desktop keeps its resolution and sharpness.

## Give a zone its own screen

In **Lighting → Layout → Sources**, choose **Device and zone**. For example, leave the keyboard on **Follow main source** and choose a second screen for the strip behind that monitor. Choose **Use screen ambience** if another effect is playing.

- Pick up to three distinct pinned screens. Saved profiles keep the assignments but cannot grant extra screen access. If you see **Confirm screen**, choose that screen again. **Revoke extra screen access** leaves the main source active. When an extra screen is unavailable, its zones sample black rather than another screen.
- **Delay** holds back color changes by up to 500 ms for that zone. Use it to align a faster light with a slower one. It cannot reduce a device’s latency.
- **Fidelity** sets the screen sampling grid for the effect. Start at **160 × 100**. Try **320 × 200** for finer detail or **Automatic** to reduce the grid under load. Motion tracking uses the smaller grid.
- **HDR** requests higher precision on compatible displays. Check the live format for the chosen screen: **HDR · FP16** confirms the capture format. **SDR** means the standard path is active even if you requested HDR.

## Place a device

1. Open **Devices** and click a device image, or choose **Lighting → Layout**. Select a name to see the corresponding shape. **Isolate** hides the others while you work.
2. Drag the name or shape to move it. Drag a corner to resize or the round handle to rotate. The eye hides a guide. The output switch controls the light.
3. Expand a controller for its channels. A badge such as **+5** counts overlapping zones. For a segmented light, move a numbered rectangle to the part of the image it should follow.
4. Save with **My layouts** or **Ctrl+S**. Layouts store placement separately. Save a profile in the library to keep the whole composition.

![An isolated keyboard with its handles, device name and position controls](images/layout.webp)

## Check the colors

In **Layout**, select one zone and open **Calibration**. Use **LED 1** to locate the start of a strip. Check red, green, blue and white before correcting channel order, direction, RGB gain or gamma. A gradient makes a reversed strip easier to spot.

Each reference lasts four seconds at 25% before player brightness. In preview, only the preview changes. During sync, the selected active zone can light up. The test cannot enable a disabled output. Choose **Stop** to end it early. **Reset** restores the zone’s default color settings and direction.

For a fixed key color, open **Lighting → My devices** and select a key to paint it. Erase its paint to let the animation take over. To adjust one LED without painting it, choose **Calibration**, select the LED and change its RGB gains or gamma. A blue dot marks the correction. **Reset** clears that LED’s adjustment.

## Start and stop sync

1. Choose a scene in **Lighting**. Close any other RGB app that controls the selected lights. Keep your current cooling controller running.
2. In **Devices**, choose outputs. [OpenRGB](OPENRGB.md) and [network lights](NETWORK.md) have their own activation steps. Choose the light in **LAN** before enabling Govee sync. Leave **Govee → Off** and all LAN rows stopped for PC-only lighting.
3. Choose **Sync**. Review any device confirmation. Choose **Apply** after changing the selection during sync. Open the information panel for device counters.
4. Minimize Prisme to keep lighting with less drawing work. **Pause** suspends capture and output. **Stop** releases the selected lighting outputs. A device may keep its last color. After sleep or lock, check which devices are selected. If display sleep stopped output, choose **Sync** again.

## Shortcuts

| Task | Keys |
| --- | --- |
| Move between controls | Tab or Shift+Tab. Use Enter, F4 or Down to open a list and Esc to cancel. |
| Enter a precise value | Focus a slider and press F2, or click the number. Enter saves. Esc cancels. Arrows adjust by one, Shift+arrow by ten. |
| Find a scene | Ctrl+F, then Page Up or Page Down |
| Undo or redo an edit | Ctrl+Z, Ctrl+Y or Ctrl+Shift+Z |
| Select and nudge zones | Ctrl+click for a group, Ctrl+A for the active layout, arrows for small moves |
| Save | Ctrl+S in Layout for placement, or in Lighting for a profile |

[Create an effect](EFFECTS.md) · [Import a layout](IMPORT-SIGNALRGB.md) · [Back to the guide](README.md)
