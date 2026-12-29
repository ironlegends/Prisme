"""Exercise two synthetic profiles in studio-lab only."""

import argparse
import json
import tempfile
import time
from pathlib import Path

from studio_windows import (
    button,
    child,
    choose,
    click,
    enabled,
    isolated,
    key,
    number,
    resize,
    title,
    visible,
    wait_for,
    write,
)
from test_studio import exists, post, process, refuse
from test_ui import CONFIG, ROOT, client_bgrx, find


def config():
    curves = []
    for name, source, points in (
        ("Boîtier", "cpu", ["20,0", "35,30", "50,42", "68,72", "86,100"]),
        ("Carte graphique", "gpu", ["20,0", "45,0", "47,30", "62,49", "85,100"]),
        ("Radiateur", "cpu", ["20,32", "44,38", "60,63", "79,100"]),
        ("Pompe", "cpu", ["20,60", "60,60", "85,100"]),
    ):
        curves.append(
            {
                "Name": name,
                "IsHidden": False,
                "CommandMode": 0,
                "MaximumCommand": 100,
                "Points": points,
                "MinimumTemperature": 20,
                "MaximumTemperature": 100,
                "SelectedTempSource": {"Identifier": f"/{source}/test/temperature/0"},
                "HysteresisConfig": {
                    "ResponseTimeUp": 3,
                    "ResponseTimeDown": 10,
                    "HysteresisValueUp": 2,
                    "HysteresisValueDown": 3,
                    "IgnoreHysteresisAtLimits": True,
                },
            }
        )
    controls, sensors = [], []
    names = [
        "Façade",
        "GPU gauche",
        "GPU droit",
        "Extraction arrière",
        "Radiateur",
        "Pompe",
        "Libre A",
        "Libre B",
        "Libre C",
    ]
    for i, name in enumerate(names):
        sensor = f"/lpc/test/fan/{i}"
        sensors.append(
            {"Identifier": sensor, "NickName": f"Sonde · {name}", "IsHidden": False}
        )
        controls.append(
            {
                "NickName": name,
                "Identifier": f"/lpc/test/control/{i}",
                "SelectedFanCurve": (
                    {"Name": curves[[0, 1, 1, 0, 2, 3][i]]["Name"]} if i < 6 else None
                ),
                "PairedFanSensor": {"Identifier": sensor, "Mode": 1},
                "IsHidden": i >= 6,
                "Enable": i < 5,
                "ManualControl": False,
                "ManualControlValue": 50,
                "MinimumPercent": 20,
                "MaximumPercent": 100,
                "SelectedOffset": 0,
                "ForceApply": False,
                "SelectedStart": 20,
                "SelectedStop": 10,
                "SelectedCommandStepUp": 8,
                "SelectedCommandStepDown": 6,
                "Calibration": [[v, v * (14 + i), False] for v in range(0, 101, 10)],
            }
        )
    return {
        "__VERSION__": "289",
        "MainWindow": {"ShowHiddenCards": False},
        ROOT: {
            "Controls": controls,
            "FanSensors": sensors,
            "FanCurves": curves,
            "CustomSensors": [],
            "TemperatureSensors": [],
        },
    }


def snapshot(h, output, name, *, prefix="cooling-"):
    if output is not None:
        from PIL import Image

        # On resize, PrintWindow can run before Win32 paints the controls.
        # Reject a system background that obscures a label.
        for _ in range(5):
            time.sleep(0.35)
            w, b, raw = client_bgrx(h)
            image = Image.frombytes("RGB", (w, b), raw, "raw", "BGRX")
            # Animated previews can exceed 65,536 distinct colors after GDI scaling.
            colors = image.getcolors(w * b)
            if colors and len(colors) > 100 and not any(
                n > 300 and p == (240, 240, 240) for n, p in colors
            ):
                break
        else:
            raise AssertionError(f"Unstable control rendering in {name}")
        image.save(output / f"{prefix}{name}.png")


def exercise(exe, output):
    if output is not None:
        output.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="prisme-cartes-") as tmp:
        root = Path(tmp)
        folder = root / "Prisme" / "FanProfiles"
        folder.mkdir(parents=True)
        data = config()
        cache = {
            "CustomConfigFolder": CONFIG,
            "CurrentConfigFileName": "Bureau.json",
        }
        for name, obj in (
            ("CACHE", cache),
            ("Bureau.json", data),
            ("Silence.json", data),
        ):
            (folder / name).write_text(json.dumps(obj), encoding="utf-8-sig")
        before = {f.name: f.read_bytes() for f in folder.iterdir()}
        with isolated(exe, root) as (h, app):
            click(h, 24)
            wait_for(lambda: visible(child(h, 548)))
            assert "Bureau.json" in title(button(h, 544))
            assert "Façade" in title(button(h, 4100))
            assert "Pompe" in title(button(h, 4143))
            for w, b in ((1344, 836), (1920, 1000), (950, 696)):
                resize(h, w, b)
                snapshot(h, output, str(w))
            click(h, 4300)
            snapshot(h, output, "compact-deplie")
            click(h, 4350)
            resize(h, 1344, 836)
            click(h, 4300)
            initial = title(button(h, 4400))
            click(h, 4410)
            assert title(button(h, 4400)) != initial
            click(h, 4420)
            assert title(button(h, 4400)) == initial
            choose(h, 4320, 1)
            assert "Carte graphique" in title(button(h, 4120))
            click(h, 4301)
            first = title(button(h, 4400))
            second = title(button(h, 4500))
            click(h, 4510)
            assert title(button(h, 4500)) != second
            assert title(button(h, 4400)) == first
            snapshot(h, output, "deplie")
            click(h, 4520)
            choose(h, 4311, 2)
            click(h, 4301)
            click(h, 4330)
            key(button(h, 4340), 39)
            assert "51 %" in title(button(h, 4340))
            choose(h, 4310, 2)
            click(h, 4300)
            resize(h, 950, 696)
            click(h, 552)
            click(h, 4161)
            assert "Libre A" in title(button(h, 4100))
            click(h, 552)
            key(button(h, 4100), 32)
            button(h, 554)
            snapshot(h, output, "controle")
            click(h, 558)
            choose(h, 556, 1)
            click(h, 557)
            key(button(h, 4180), 39)
            assert "51 %" in title(button(h, 4180))
            snapshot(h, output, "simulation")
            click(h, 550)
            click(h, 4100)
            click(h, 558)
            assert "51 %" in title(button(h, 4180))
            click(h, 559)
            assert not enabled(button(h, 4180))
            click(h, 558)
            choose(h, 554, query="Extraction")
            assert "Extraction" in title(button(h, 554))
            click(h, 555)
            assert "Boîtier" in title(button(h, 541))
            assert not enabled(button(h, 98))
            key(button(h, 543), 39)
            assert enabled(button(h, 98))
            snapshot(h, output, "editeur")
            click(h, 550)
            click(h, 4170)
            refuse(h, 99, "Prisme · Cooling")
            assert enabled(button(h, 98))
            click(h, 94)
            choose(h, 541, 3)
            assert not enabled(button(h, 95))
            choose(h, 544, 1)
            click(h, 548)
            assert not enabled(button(h, 95))
            click(h, 551)
            assert not visible(child(h, 100)) and not visible(child(h, 103))
            snapshot(h, output, "reglages")
            click(h, 99)
            wait_for(lambda: "Bureau.json" in title(button(h, 544)))
            chosen = root / "Copie été.json"
            chosen.write_text(json.dumps(data), encoding="utf-8")
            click(h, 549)
            dialog = wait_for(lambda: find("#32770", "Importer un fichier"))
            assert process(dialog) == process(h)
            write(dialog, 1148, str(chosen))
            assert post(button(dialog, 1), 0xF5, 0, 0)
            wait_for(lambda: not exists(dialog))
            wait_for(lambda: chosen.name in title(button(h, 544)))
            click(h, 548)
            assert not enabled(button(h, 95))
            assert chosen.read_text(encoding="utf-8") == json.dumps(data)
            assert not (app / "Ventilation").exists()
            click(h, 550)
            personal = app / "courbes-locales-v1.json"
            assert not personal.exists()
            choose(h, 4450, 0)
            assert not enabled(button(h, 4459))
            click(h, 4454)
            assert "/ 6" in title(button(h, 4451))
            click(h, 4455)
            assert "/ 5" in title(button(h, 4451))
            choose(h, 4451, 2)
            number(h, 4452, 53)
            number(h, 4453, 44)
            snapshot(h, output, "courbe")
            click(h, 4456)
            assert not personal.exists()
            click(h, 4450)
            click(h, 4457)
            assert "Courbe locale 1" in title(button(h, 4140))
            assert json.loads(personal.read_bytes())["slots"][0][2] == [53, 44]
            choose(h, 4320, 4)
            assert "Courbe locale 1" in title(button(h, 4120))
            click(h, 4120)
            refuse(h, 4459, "Prisme · Cooling")
            assert not enabled(button(h, 4457))
            click(h, 4456)
            choose(h, 4450, 3)
            assert "/ 5" in title(button(h, 4451))
            click(h, 4457)
            assert "Courbe locale 2" in title(button(h, 4141))
            choose(h, 544, 0)
            click(h, 4100)
            click(h, 558)
            number(h, 4718, 24)
            click(h, 4721)
            choose(h, 4700, 1)
            choose(h, 4701, 5)
            number(h, 4710, 72)
            snapshot(h, output, "melange")
            click(h, 4722)
            number(h, 4711, 4)
            number(h, 4713, 8)
            snapshot(h, output, "reponse")
            click(h, 4723)
            click(h, 4726)
            number(h, 4717, 1700)
            snapshot(h, output, "etalonnage")
            click(h, 4724)
            trials = app / "ventilation-simulations-v1.dpapi"
            wait_for(trials.is_file)
            assert b"probe" not in trials.read_bytes()
            click(h, 550)
            click(h, 4101)
            click(h, 558)
            click(h, 4721)
            choose(h, 4700, 4)
            choose(h, 4702, 0)
            assert "Façade" in title(button(h, 4702))
            snapshot(h, output, "synchronisation")
            click(h, 4724)
        with isolated(exe, root) as (h, app):
            click(h, 24)
            wait_for(lambda: visible(child(h, 4450)))
            click(h, 4100)
            click(h, 558)
            assert "24 s" in title(button(h, 4718))
            click(h, 4721)
            assert "Courbe locale 2" in title(button(h, 4701))
            assert "72 °C" in title(button(h, 4710))
            click(h, 4722)
            assert "4 °C" in title(button(h, 4711))
            assert "8 s" in title(button(h, 4713))
            click(h, 4723)
            assert "1700" in title(button(h, 4717))
            click(h, 550)
            click(h, 4101)
            click(h, 558)
            click(h, 4721)
            assert "Façade" in title(button(h, 4702))
            click(h, 550)
            click(h, 4163)
            click(h, 4140)
            assert "53 °C" in title(button(h, 4452))
            assert "44 %" in title(button(h, 4453))
            click(h, 4459)
            dialog = wait_for(lambda: find("#32770", "Prisme · Cooling"))
            assert process(dialog) == process(h)
            assert post(child(dialog, 6), 0xF5, 0, 0)
            wait_for(lambda: not exists(dialog))
            wait_for(lambda: json.loads(personal.read_bytes())["slots"][0] is None)
            assert json.loads(personal.read_bytes())["slots"][1] is not None
        print("OK · creation, duplication, simulated assignment, reopening and deletion")
        print("OK · mixing, delays, hysteresis, calibration and persistent sync")
        assert {f.name: f.read_bytes() for f in folder.iterdir()} == before
        print(
            "OK · cards, keyboard, search, profiles, safeguards and read-only reimport"
        )


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("exe", type=Path)
    parser.add_argument("--captures", type=Path)
    args = parser.parse_args()
    exercise(args.exe, args.captures)
