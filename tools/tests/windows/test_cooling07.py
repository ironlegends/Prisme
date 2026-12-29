"""Exercise seven simulated fan modes against a disposable V289 lab profile."""

import argparse
import json
import tempfile
from pathlib import Path

from studio_windows import (
    button,
    child,
    choose,
    click,
    enabled,
    isolated,
    number,
    resize,
    title,
    visible,
    wait_for,
)
from test_ui import CONFIG, ROOT
from test_cooling import config, snapshot


def open_card(h, slot):
    click(h, 550)
    click(h, 4360 + slot)
    button(h, 4740)


def check(h, control, expected):
    actual = title(button(h, control))
    assert expected in actual, (control, expected, actual)


def exercise(exe, captures):
    if captures:
        captures.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="prisme-cooling07-") as tmp:
        root = Path(tmp)
        folder = root / "Prisme" / "FanProfiles"
        folder.mkdir(parents=True)
        profile = config()
        profile[ROOT]["FanCurves"].append(
            {
                "Name": "RPM test",
                "CommandMode": 1,
                "IsHidden": False,
                "Points": ["35,420", "85,1260"],
            }
        )
        cache = {
            "CustomConfigFolder": CONFIG,
            "CurrentConfigFileName": "Example.json",
        }
        for name, data in (("CACHE", cache), ("Example.json", profile)):
            (folder / name).write_text(json.dumps(data), encoding="utf-8")
        original = {p.name: p.read_bytes() for p in folder.iterdir()}
        with isolated(exe, root, language=None) as (h, app):
            click(h, 24)
            wait_for(lambda: visible(child(h, 4360)))
            resize(h, 950, 696)
            snapshot(h, captures, "07-cards")
            open_card(h, 0)
            check(h, 4740, "Graph")
            choose(h, 556, 4)
            assert not enabled(button(h, 4742))
            choose(h, 556, 0)
            choose(h, 4740, 1)
            check(h, 4740, "Linear")
            number(h, 4743, 30)
            number(h, 4744, 80)
            number(h, 4745, 26)
            number(h, 4746, 92)
            choose(h, 4740, 4)
            check(h, 4740, "Trigger")
            click(h, 4721)
            choose(h, 4751, 2)
            number(h, 4752, 3)
            number(h, 4181, 95)
            number(h, 4718, 35)
            click(h, 4722)
            number(h, 4713, 1)
            number(h, 4714, 2)
            number(h, 4715, 25)
            snapshot(h, captures, "07-trigger")
            choose(h, 4740, 5)
            check(h, 4740, "Flat")
            click(h, 4742)
            number(h, 4750, 980)
            check(h, 4750, "980")
            snapshot(h, captures, "07-rpm")
            click(h, 4742)
            choose(h, 4740, 0)
            check(h, 4740, "Auto")
            number(h, 4747, 7)
            number(h, 4748, 8)
            number(h, 4749, 3)
            resize(h, 1344, 836)
            snapshot(h, captures, "07-auto")
            open_card(h, 1)
            choose(h, 4740, 3)
            check(h, 4740, "Mix")
            choose(h, 4700, 5)
            choose(h, 4701, 2)
            number(h, 4710, 51)
            check(h, 4701, "Radiateur")
            snapshot(h, captures, "07-mix")
            open_card(h, 2)
            choose(h, 4740, 6)
            check(h, 4740, "Sync")
            choose(h, 4702, 0)
            number(h, 4755, 12)
            click(h, 4756)
            check(h, 4702, "Façade")
            click(h, 4724)
            vault = app / "ventilation-simulations-v1.dpapi"
            wait_for(vault.is_file)
            assert b"program" not in vault.read_bytes()
        with isolated(exe, root, language=None) as (h, app):
            click(h, 24)
            wait_for(lambda: visible(child(h, 4360)))
            open_card(h, 0)
            check(h, 4740, "Auto")
            check(h, 4743, "30 °C")
            check(h, 4747, "7 %")
            check(h, 4749, "3 s")
            click(h, 4721)
            check(h, 4751, "Heat spike")
            check(h, 4752, "3 s")
            open_card(h, 1)
            click(h, 4721)
            check(h, 4700, "A + B")
            check(h, 4701, "Radiateur")
            open_card(h, 2)
            click(h, 4721)
            check(h, 4702, "Façade")
            check(h, 4755, "12 %")
            click(h, 550)
            click(h, 4143)
            assert not enabled(button(h, 98))
            snapshot(h, captures, "07-pump")
            assert not (app / "Ventilation").exists()
        assert {p.name: p.read_bytes() for p in folder.iterdir()} == original
        print(
            "OK · Seven curve families, RPM, temperature history, saved settings and protected pump"
        )


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("exe", type=Path)
    parser.add_argument("--captures", type=Path)
    args = parser.parse_args()
    exercise(args.exe, args.captures)
