# Build a lighting effect

Use **Lighting** to choose a base scene. Start in local preview. Editing a scene while synced can change the lights immediately.

## Animate a layer

1. In **Lighting → Layers**, choose **Add**. Pick a pattern, two colors and a blend mode. Drag a rectangle on the preview to limit the effect to that area.
2. Open **Animation**. Choose **Pulse**, set the target to **Opacity** and try a four-second period. Set the start to 12% and the end to 100% for a slow fade.
3. Open **Curve**. Add a point and drag it. The first and last points stay at the ends. The X and Y fields also accept precise values. Use **Ctrl+Z** to undo a drag.
4. Choose **Export** to create a new `.prisme-fx.json` file. **Import** replaces the layer stack after confirmation. Try [Dawn](../examples/Dawn.prisme-fx.json) for a two-layer example.

![The Layers page with an animation curve: four points, their position and the buttons to add or remove one](images/curve.webp)

Up to eight layers can use four animations each. They run in order. A curve supports 2–16 points and linear, smooth or stepped interpolation. An empty point list uses the selected interpolation between the two ends.

| Input | What drives it |
| --- | --- |
| Pulse, ramp, triangle | Time, period from 0.1 to 3,600 seconds and a phase offset |
| Bass, mid, treble, peak | The selected **Audio** scene after consent. Windows playback audio only. |
| Brightness, red, green, blue | The base image sampled before layers are drawn |

An animation can adjust opacity, hue, color mixing, angle, the visible width or height, or the mask position. Audio inputs require the Audio scene. The layer stays inactive while that source is unavailable.

## Exchange files safely

Effect files are declarative. They contain no program code, device access or source permissions. Prisme accepts files up to 256 KiB on fixed local drives. Use [offline validation commands](API.md#offline-commands) to check files without applying them. Files from other effect engines require conversion.

See [Macros](MACROS.md) to schedule a saved effect or trigger a sequence.
