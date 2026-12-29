# Local effect packs

Open **Library → Effect packs** and choose **Fjord** or **Lanterns**. Each collection includes two animated effects. Pick a card to preview its layers. Pause and replay affect only this preview. Use **Import…** to browse a local `.prisme-pack.json` file. A rejected file leaves the previous pack open. Older packs remain readable; entries using the retired video track do not appear or play, and importing never changes the original file.

* **New profile** keeps the selected effect in your library without applying it. Prisme skips slots used by profiles or macros and excludes the new profile from automatic playback. You can rename it and include it in playback later.
* **Apply** changes the current scene and stops profile playback. Resume the studio first. If outputs are already active, Prisme asks for confirmation. Applying a recipe does not switch on an output.
* **Export effect** saves the selected card. **Export pack** saves the whole collection. **Export current scene** packages your own generated scene, independently of the selected preview. Choose a fresh filename for each export.

Browsing keeps the pack in memory until you leave the library or close the browser. The preview uses a neutral canvas. Apply and New profile retain your local brightness, grading, motion, LED painting and layout. The resulting light can therefore differ from the preview. A recipe replaces the scene, palette, speed, orientation, overlay and layers.

## Declarative SDK v1

Save this UTF-8 JSON example as `Harbour.prisme-pack.json`. Adjust the two RGB colors, the rectangle in `mask` or the period in milliseconds, then validate and import the file again.

```json
{
  "format": "prisme.pack.v1",
  "name": "Harbour",
  "effects": [
    {
      "name": "Morning fog",
      "scene": {"Art": "Mist"},
      "colors": [[8, 20, 41], [78, 159, 183]],
      "speed": 30,
      "layers": [
        {
          "enabled": true,
          "art": "Ribbon",
          "first": [32, 18, 40],
          "second": [251, 162, 94],
          "speed": 20,
          "angle": 8,
          "mask": [0, 35, 100, 30],
          "blend_mode": 1,
          "opacity": 40,
          "links": [
            {"source": "Triangle", "target": "Opacity", "period_ms": 9000,
             "range": [12, 65], "curve": "Smooth"}
          ]
        }
      ]
    }
  ]
}
```

The [Fjord](../examples/packs/Fjord.prisme-pack.json) and [Lanterns](../examples/packs/Lanterns.prisme-pack.json) source files include keyframes, masks and animated layer positions. To find a pattern's exact identifier, export a scene that uses it.

### Offline tools

Run these commands from the project directory with `prisme.exe` on your path. The second command extracts effect **2**, counting from 1, to a new file.

```powershell
prisme.exe --check-pack .\examples\packs\Fjord.prisme-pack.json | ConvertFrom-Json
prisme.exe --export-pack .\examples\packs\Fjord.prisme-pack.json 2 .\Ferry.prisme-pack.json | ConvertFrom-Json
```

The validator returns the format and the number of available effects and their layers. Fjord has two effects and two layers. It omits your file path and the names you chose. Invalid inputs and existing export targets produce a JSON error and a nonzero exit status. Neither command opens the studio or applies a scene.

### Format rules

Use a fixed local drive, an existing directory and the `.prisme-pack.json` extension. Relative paths resolve from the current working directory. Avoid parent-directory components, junctions, symlinks, device paths and network shares. Files are limited to 512 KiB. Unknown and duplicate fields are errors. Use named JSON objects, case-sensitive enum names, integer measurements and boolean flags.

| Field | Accepted values |
| --- | --- |
| `format` | Exactly `"prisme.pack.v1"` |
| `name` | Pack and effect names use 1–32 UTF-16 code units, with no surrounding whitespace, controls, line separators or directional overrides. Effect names must be distinct after lowercasing. |
| `effects` | 1–24 effect objects |
| `scene` | `Aurora`, `Spectrum`, `Gradient`, `Solid`, `Breathe`, `Neon`, `Sweep`, `Flame`, `Ocean`, `Prism`, `Stars` or an object such as `{"Art":"Mist"}` |
| `colors` | Two RGB triples. Each channel is 0–255. |
| `speed` | 0–100 for the generated pattern. |
| `vertical` | Optional, defaults to `false` |
| `overlay` | Optional object containing `art`, `opacity` and `blend_mode`. Omit it for no overlay. |
| `layers` | Optional array of up to eight layers, drawn in order over the base and overlay |

### Layers and links

Use the layer fields in the example. The [pattern catalogue](../src/art.rs) includes names like `"Mist"` and grouped identifiers like `{"Landscape":"Lighthouse"}`. For a solid layer, set `art` to `null`. The `first` and `second` colors are RGB triples. Layer `speed` and `opacity` range from 0 to 100. Set `angle` in degrees from 0 to 359. The four percentages in `mask` specify left, top, width and height. The rectangle must fit the canvas and both dimensions must be positive. Blend modes are 0 normal, 1 add, 2 multiply and 3 screen.

Each layer can include up to four `links`, processed in order. Disabled layers are validated too.

| Link field | Accepted values |
| --- | --- |
| `source` | `Pulse`, `Ramp`, `Triangle`, `Brightness`, `Red`, `Green`, `Blue`. Picture signals sample the generated frame. |
| `target` | `Opacity`, `Hue`, `ColorMix`, `Angle`, `RevealX`, `RevealY`, `PositionX` or `PositionY` |
| `range` | Optional start and end percentages, default `[0,100]`. Reverse them to invert the output. |
| `period_ms` | Optional, 100–3,600,000, default 4000 |
| `phase` | Optional percentage from 0 to 100, default 0 |
| `curve` | Optional `Linear` (default), `Smooth` or `Hold` |
| `keys` | Optional array, empty or 2–16 `[input,output]` percentage pairs. Inputs strictly increase from 0 to 100. |

The SDK combines Prisme's built-in renderers. It accepts no scripts, executable modules, file references, network resources, device maps, permissions, automation or third-party plug-ins. Screen, sensor and audio scenes, retired sources and audio-driven links cannot be packaged. Export carries the visual recipe and its names. Review those names before sharing a file.
