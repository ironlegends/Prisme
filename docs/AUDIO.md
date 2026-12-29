# Audio and motion

Open **Audio** to preview 16 frequency bands with synthetic signals. Try the bass, mids and treble tabs or the rhythm pattern. These simulations use generated levels and play no sound. Live analysis requires a separate confirmation and uses the Windows playback output through WASAPI loopback. Prisme never requests microphone input or records audio.

## Tune the lights

Choose **Default**, **Bass**, **Voice** or **Cinema**. Presets set the three gains and the response times. They preserve your selected channel, shape and palette.

- **Channel** defaults to the energy mix of all channels. **Left** and **Right** isolate one side on stereo outputs. Other layouts use the mix.
- **Threshold** ignores quiet levels in each band, from 0% to 50% of full scale. **Attack** controls how quickly the lights brighten (0–500 ms). **Release** softens fading (0–2,000 ms). Zero follows the analyzer directly. A longer time produces a gentler change.
- **Bass**, **Mids** and **Treble** scale bands 1–5, 6–11 and 12–16 from 0% to 200%. They affect lighting only. The reset icon returns all gains to 100%. Choose **Default** to reset the threshold and timing as well.

The settings travel with your profile. A profile stores neither samples nor permission to open a source. Older profiles keep their original response.

## Motion

From **Lighting**, open the motion editor. Choose **Halo** or **Traces** for the selected screen. **Sensitivity** sets how much movement triggers the light. **Radius** sets the size of the lit area (50–200%). **Decay** controls how long it takes the light to fade (50–1,000 ms). Reset switches motion off and restores 100% radius and 240 ms decay.

## Checks

Synthetic unit tests use generated stereo tones, silence, packet splits and moving blocks. Run `cargo test --offline --locked --bin prisme -- audio:: ui::sound:: motion:: studio::tests::audio_gain`. The isolated Windows bench `python tools/tests/windows/test_audio07.py PATH_TO_STUDIO_LAB_EXE` declines audio access, exercises the controls and reloads a saved profile. These checks do not exercise a physical endpoint.
