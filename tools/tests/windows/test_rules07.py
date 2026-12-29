"""Check the isolated studio-lab editor with synthetic lighting data only."""

import json
import sys
from pathlib import Path

from studio_windows import (
    button,
    choose,
    click,
    enabled,
    isolated,
    number,
    resize,
)
from test_ui import wait_for


def check(exe):
    with isolated(exe, language="en") as (h, data):
        path = data / "macros.json"

        def books():
            return json.loads(path.read_bytes())

        resize(h, 950, 696)
        click(h, 26)
        click(h, 566)
        choose(h, 5407, 2)
        click(h, 5427)
        choose(h, 5430, 1)
        choose(h, 5431, 5)
        number(h, 5432, 42)
        choose(h, 5433, 3)
        number(h, 5434, 8)
        click(h, 5442)
        click(h, 5435)
        click(h, 114)
        wait_for(path.is_file)
        program = books()[0]["rules"][0]["program"]
        assert program["condition"] == "PlaylistOff"
        assert program["join"] == {"And": {"BrightnessBelow": 42}}
        assert program["counter"] == {"Set": 8}
        assert program["variable"] == "C"
        assert not enabled(button(h, 119))

        click(h, 5421)
        choose(h, 5436, 0)
        wait_for(lambda: len(books()) == 2)
        assert [r["value"] for r in books()[1]["rules"]] == ["DC", "AC"]
        click(h, 5421)
        choose(h, 5437, 0)
        wait_for(lambda: len(books()) == 3)
        assert len(books()[2]["rules"]) == 3
        assert not any(r["enabled"] for r in books()[2]["rules"])

        portable = data / "lighting.prisme-macros.json"
        rule = {
            "on": "BatteryBelow",
            "value": "20",
            "steps": [
                {"action": {"Level": 35}, "counter": "Increment"},
                {
                    "action": "Previous",
                    "delay_ms": 500,
                    "condition": {"CounterAtLeast": 2},
                },
            ],
        }
        sheet = {
            "format": "prisme-lighting-v1",
            "layers": [{"name": "Night", "rules": [rule]}],
        }
        portable.write_text(json.dumps(sheet), encoding="utf-8")
        choose(h, 5419, 0)
        wait_for(lambda: len(books()) == 4)
        imported = books()[3]["rules"][0]
        assert imported["trigger"] == "BatteryBelow" and not imported["enabled"]
        assert imported["program"]["then"][0]["delay_ms"] == 500
        assert not enabled(button(h, 115))
        assert not enabled(button(h, 119))
        before = path.read_bytes()
        rule["steps"][1]["run"] = "unsupported"
        portable.write_text(json.dumps(sheet), encoding="utf-8")
        choose(h, 5419, 0)
        assert path.read_bytes() == before

    print("OK · paired guards, counters, layer presets, lighting import")


if __name__ == "__main__":
    check(Path(sys.argv[1]))
