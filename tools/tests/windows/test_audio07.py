"""Exercise synthetic audio and motion controls on the isolated studio-lab only."""

import json
import sys
from pathlib import Path
from tempfile import TemporaryDirectory

from studio_windows import (
    button,
    choose,
    click,
    enabled,
    isolated,
    number,
    resize,
    title,
    tool,
    write,
)
from test_studio import refuse
from test_ui import child, wait_for


def check_values(h, expected):
    for control, value in expected.items():
        actual = title(button(h, control))
        assert value in actual, (control, value, actual)


def exercise(exe):
    with TemporaryDirectory(prefix="PrismeResponse-") as folder:
        root = Path(folder)
        audio = {
            6100: "Custom",
            6101: "Right",
            6102: "8 %",
            6103: "70 ms",
            6104: "630 ms",
        }
        motion = {6105: "175 %", 6106: "710 ms"}
        with isolated(exe, root, language="en") as (h, data):
            resize(h, 950, 696)
            source = title(button(h, 405))
            tool(h, "Audio")
            check_values(h, {6100: "Default", 6101: "Mix", 6102: "0 %"})
            choose(h, 6100, 1)
            check_values(h, {6100: "Bass", 910: "160 %", 6103: "10 ms"})
            choose(h, 6101, 2)
            choose(h, 6100, 2)
            check_values(h, {6100: "Voice", 6101: "Right", 911: "145 %"})
            for signal in range(914, 918):
                click(h, signal)
            for control, n in [(6102, 8), (6103, 70), (6104, 630)]:
                number(h, control, n)
            check_values(h, audio)
            refuse(h, 918, "Prisme · Local source")
            check_values(h, audio)
            click(h, 919)
            assert title(button(h, 405)) == source
            click(h, 426)
            assert not enabled(button(h, 6105))
            click(h, 801)
            number(h, 6105, 175)
            number(h, 6106, 710)
            click(h, 802)
            check_values(h, motion)
            assert not child(h, 807)
            click(h, 809)
            assert title(button(h, 405)) == source
            click(h, 29)
            write(h, 206, "Synthetic response")
            click(h, 591)
            wait_for((data / "collections.json").is_file)
            look = json.loads((data / "collections.json").read_bytes())["slots"][0][
                "look"
            ]
            assert look["audio_response"] == {
                "gate": 8,
                "attack_ms": 70,
                "release_ms": 630,
                "channel": "right",
            }
            assert look["audio_gains"] == [65, 145, 100]
            assert look["motion"]["radius"] == 175 and look["motion"]["fade_ms"] == 710
        with isolated(exe, root, language="en") as (h, _):
            resize(h, 1344, 836)
            click(h, 29)
            choose(h, 590, 0)
            tool(h, "Audio")
            check_values(h, audio)
            choose(h, 6100, 0)
            check_values(h, {6100: "Default", 6101: "Right", 6104: "0 ms"})
            click(h, 919)
            click(h, 426)
            check_values(h, motion)
            click(h, 808)
            assert not enabled(button(h, 6106))
    print(
        "OK · synthetic audio, motion, refused input permissions and profile round trip"
    )


if __name__ == "__main__":
    exercise(Path(sys.argv[1]))
