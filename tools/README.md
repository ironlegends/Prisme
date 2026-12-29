# tools: commands around Prisme

Nothing here ships inside the app, except `mobile-ui-client.mjs`. The first lines of each file say what it does, how to run it, what it needs and what it touches. Read them before running it: `git grep -m1 -E '^("""|# |// |//! )' -- ':(glob)tools/*.*'`.

Tests live in [tests](tests/README.md). `tests/run_all.py` runs all that need no hardware.

| Tool | Use it to | Touches the running PC? |
| --- | --- | --- |
| `build.ps1` | Check the format, run Clippy and tests, build the release | No |
| `build-start.ps1`, `first-run.cs` | Build the [optional first-run guide](../docs/BUILD.md#build-the-app) for one Windows ZIP | Build only |
| `update-local.ps1` | Replace the installed app or roll back, see [Update](../docs/UPDATE.md) | **Yes with `-Apply`.** Checks only by default |
| `prepare_openrgb.py` | Prepare the optional OpenRGB kit, see [OpenRGB](../docs/OPENRGB.md) | No |
| `verify_render.py` | Compare the GPU rendering with the reference images | Uses the GPU, off screen |
| `video-playback.py`, `video-gpu.ps1` | Measure Prisme or SignalRGB during a real video | **Yes.** Covers the screen, and synced lights follow it |
| `measure.ps1` | Measure CPU and memory, outputs off | Starts a second Prisme |
| `measure-gpu.ps1` | Compare GPU use with SignalRGB, outputs off | **Yes, ask first.** It needs SignalRGB open, and SignalRGB stops the fan engine of an owner build. It starts the installed Prisme unless you pass `-Program` |
| `measure_openrgb.py`, `measure_openrgb_stream.py` | Measure the OpenRGB server alone | Local ports only. Rewrites a file in `proof/` |
| `monitor_network.py` | Count the network sockets of the running programs | Reads only |
| `mobile-studio-preflight.ps1` | Check the private phone route before a trial | Reads the local Tailscale state |
| `report.py`, `compare_video.py`, `compare_previews.py`, `preview_fingerprint.py` | Summarize or compare saved measurements | No |
| `timing.rs` | Time the pauses between USB reports, with no device | No |
| `mobile-native-lab/` | Separate lab program for the first pairing design, see [its guide](mobile-native-lab/README.md) | Local ports only |
| `mobile-ui-client.mjs` | Page script of the supervised phone pilot, embedded by `src/mobile_studio.rs` | |
| `rust-1.100.1.json` | Addresses and digests of the Rust version used | |
