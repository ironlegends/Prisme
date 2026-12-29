# Macros

Open **Macros** and choose a layer. Each layer groups rules, called **Automations** in the phone app. A rule has a trigger, a value and one or more ordered steps.

![The Macros page: the rule Movie night being edited, started by the app movies.exe, next to the five rules of the layer Every day](images/automations.webp)

## Build and test a sequence

1. Select the evening template. Change the local time if needed.
2. Choose a scene for step 1. Select **Add step**, choose a brightness action and edit its percentage. Set **Delay** to 1500 ms for a change 1.5 seconds later.
3. Choose a condition for the second step, such as **Playlist stopped**. Prisme checks the condition after the delay. A false condition skips that step and continues. **Repeats** counts complete passes, including the first.
4. Use the step menu to review each action and delay. The arrows move the selected step. Select **Add rule** to save.
5. Turn on **Enable for this session**. Select an enabled rule and press **Test** to run its saved actions immediately, respecting delays and conditions. A test replaces pending sequences. It can affect outputs already in use. **Stop** cancels pending steps. Turn off the session switch to also disable future triggers.

Saving a rule, switching layers or restarting Prisme leaves automation off. A single layer can run at a time. **Manage layer** lets you rename or delete layers. A phone approved for lighting edits the same rules and layers from **More → Automations**, with the same limits.

## Combine conditions and remember values

Select a step and open **Details** beside **Condition**. Once configured, the button may read **AND**, **OR** or **Counter**.

1. Pick the first test, such as **Playlist stopped**. Select **AND** and choose **Brightness ≥ 60 %** for the second test. Edit the number to change the threshold. **OR** accepts either test. **None** removes the second test. **Always** makes an OR expression unconditionally true.
2. Choose A, B, C or D. Each is a whole number shared by the rules in the current session. The selected variable applies to both counter tests and the operation on this step. Select **Counter = Brightness** to remember the level before the action. You can also add one, subtract one or assign a number. Values stay between 0 and 100.
3. For a later step, select the same letter and choose a counter threshold. To restrict a step to one pass through a repeating sequence, select **Pass** and enter a number between 1 and **Repeats**.

Prisme checks both conditions after the delay, before changing any counter. A skipped step leaves all four values intact. Concurrent rules share values in the order their steps run. Finishing a sequence leaves the values available to other rules. **Stop**, **Test**, pausing, changing layers or disabling automation clears them. Only the operations are saved.

## Start from a layer preset

**Manage layer → Layer presets** adds a separate layer with two disabled rules. **Power supply** sets brightness to 30% on battery and 75% on mains. **Idle** dims after ten minutes and restores 80% on activity. **Local time** selects the first two saved profiles eligible for automation at 08:00 and 18:30. Empty selections fall back to Aurora and Ocean respectively. Review the chosen slots before enabling either rule.

**Combine layers** adds a new layer with copies of the current layer’s rules followed by rules from the chosen layer. Matching rules from the second layer are skipped even if their enabled flags differ. Both source layers stay intact. Review overlapping triggers and shared variables, then enable the copies you want and turn on the session switch.

## Record steps

**Record steps** pauses automation and opens six local buttons. Click them or use Tab and Enter while Prisme is in front. Prisme records the chosen actions and intervals between presses. **Use steps** replaces the draft sequence. **Cancel** keeps the previous draft. Nothing is played or saved by recording alone. Prisme does not capture typed text, raw keys or mouse positions, inject input, run scripts or launch applications.

## Triggers and limits

- Enter an executable name without a path for foreground, start and exit triggers. Idle and activity triggers use seconds. A clock trigger uses 24-hour local time. Detection starts with a baseline and reacts to subsequent changes. Prisme checks processes in the background. A late or incomplete snapshot resets the baseline for affected triggers.
- **Power supply** takes `AC` for mains or `DC` for battery. **Low battery** takes an integer from 1 to 100 and fires when the reported charge falls strictly below it. Prisme reads Windows power status only for enabled power rules in an active layer. An unknown reading clears the affected baseline. A missing battery cannot count as an empty one. No power settings change.
- For shortcuts enter a digit from 1 to 9 or F1 through F11. Windows registers Ctrl+Alt with that key only while the layer is enabled. A shortcut conflict leaves automation off. A media command requires a shortcut and a single immediate action. Pause must be the last step in a single pass.
- A rule supports 32 steps, 16 passes, 256 total steps, 60 seconds per delay and ten minutes of programmed delays in total. Delays are minimums. The Windows timer normally advances one step every 50 ms. Up to 32 different rules can run concurrently. Repeated triggers for a running rule are ignored.
- Light rules keep running while the PC is locked or its screen is off, from their trigger and from **Test**. A rule waits as a whole as soon as one of its steps needs the screen or the sound: Screen ambience, a profile that uses it, or a media command. A foreground trigger also waits while the PC is locked. At wake-up these rules start from a new baseline. In the meantime the next and previous scenes skip Screen ambience, and playback skips the profiles that use it. Pausing Prisme still stops every rule.
- Rules cannot enable outputs or select private audio sources. Saved profiles use local slot numbers. Review those references when moving files between PCs.

## Exchange layers

**Export** creates a new `*.prisme-macros.json` file in `%LOCALAPPDATA%\Prisme`. To import, put a copy there, choose **Import…** and select the file. Imported layers are appended and all imported rules are disabled. Existing Prisme `macros.json` files use the same array format. Give a copy the portable suffix to import it. Media shortcuts remain local and prevent export or import of the affected file. Unknown fields, missing or sensitive profiles and oversized files are rejected. The local collection is limited to 4 MiB, 1,024 layers and 4,096 rules.

### Write a lighting sequence in JSON

The importer also accepts a UTF-8 object in Prisme’s `prisme-lighting-v1` format. Save the following example as `evening.prisme-macros.json`. After import and explicit activation, the first pass remembers the starting brightness in B and selects Aurora. Each pass checks B and the current playlist state 1.5 seconds later.

```json
{
  "format": "prisme-lighting-v1",
  "layers": [{
    "name": "Evening",
    "rules": [{
      "on": "Clock",
      "value": "18:30",
      "repeat": 2,
      "steps": [
        {"action": {"Scene": 1}, "condition": {"Pass": 1}, "variable": "B", "counter": "Brightness"},
        {"action": {"Level": 35}, "delay_ms": 1500, "variable": "B",
         "condition": {"CounterAtLeast": 60}, "join": {"And": "PlaylistOff"}}
      ]
    }]
  }]
}
```

| Field | Accepted data |
| --- | --- |
| Layer | `name` of 1–32 UTF-16 units and an array of `rules`. No control characters or leading or trailing whitespace. |
| Rule | `on` is `Foreground`, `Start`, `Exit`, `Idle`, `Resume`, `Clock`, `Shortcut`, `Power` or `BatteryBelow`. Supply `value` as a string. Include at least one step. Optional `repeat` defaults to 1. |
| Step action | `"Next"`, `"Previous"`, `"TogglePlaylist"`, `"Pause"`, `{"Level":35}`, `{"Scene":1}` or `{"Saved":0}`. Scene indices follow [the built-in list](../src/studio.rs). Slot indices start at zero. Audio selections are rejected. Old Game and Camera entries stay readable but are hidden and never run, including the rest of a rule containing one of them. |
| Optional step fields | `delay_ms` defaults to zero. `condition` defaults to `"Always"`. Add `join` with one `And` or `Or` test. |
| Tests | `"Always"`, `"PlaylistOn"`, `"PlaylistOff"`, `"BelowHalf"`, `"AtLeastHalf"`, `{"Pass":1}` or a threshold object such as `{"BrightnessBelow":40}`. Threshold names are `BrightnessBelow`, `BrightnessAtLeast`, `CounterBelow` and `CounterAtLeast`, with values from 1 to 100. |
| Variables | `variable` is `"A"` by default, or `"B"`, `"C"`, `"D"`. Optional `counter` is `"Increment"`, `"Decrement"`, `"Brightness"` or `{"Set":0}` through `{"Set":100}`. |

The [converter](../src/rules/files/lighting.rs) turns each sequence into a native rule. Use named objects for layers, rules and steps. Omit unused fields instead of setting them to `null`. One invalid step rejects the whole import. The example uses Prisme’s local schema. It does not describe SignalRGB’s internal data.

**Manage layer → Import layer names** reads the names of empty SignalRGB layers in the current Windows account. This supports only the `Macroblocks\Layers` structure with a single `Name` string per layer. Unrecognized or populated layers stop the import. SignalRGB rules, scripts and activation settings are never converted. Recreate supported triggers and actions using the editor. The [SignalRGB macro guide](https://docs.signalrgb.com/guides/advanced-features/macros/) describes the original controls.
