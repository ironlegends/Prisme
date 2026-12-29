"""Exercise native devices, dashboards, profiles and macros in the isolated lab only."""

import json
import sys
import tempfile
import time
from pathlib import Path

from studio_windows import (
    button,
    choose,
    click,
    enabled,
    isolated,
    key,
    number,
    resize,
    title,
    tool,
    write,
)
from test_studio import refuse
from test_ui import child, visible, wait_for


def read(path):
    return json.loads(path.read_bytes())


def workspace(exe):
    with isolated(exe) as (h, data):
        profiles = data / "collections.json"
        macros = data / "macros.json"
        resize(h, 950, 696)
        choose(h, 405, query="Aurore boréale")
        click(h, 23)
        previous = title(button(h, 81))
        click(h, 840)
        assert "BlackWidow" in title(button(h, 440))
        click(h, 23)
        choose(h, 853, 4)
        assert "ARGB · 5" in title(button(h, 440))
        click(h, 23)
        choose(h, 846, 2)
        assert "EVGA" in title(button(h, 440))
        click(h, 23)
        click(h, 855)
        assert "Govee" in title(button(h, 440))
        click(h, 23)
        assert title(button(h, 81)) == previous
        print("OK · zone access preserves output selection")
        click(h, 25)
        for i, name in enumerate(["Général", "Jeu", "Refroidissement", "Mémoire"]):
            choose(h, 830, i)
            assert name in title(button(h, 830))
        click(h, 401)
        assert "Refroidissement" in title(button(h, 830))
        print("OK · sensor dashboards and cancellation")
        tool(h, "Audio")
        click(h, 904)
        click(h, 908)
        click(h, 916)
        number(h, 910, 125)
        number(h, 911, 0)
        refuse(h, 918, "Prisme · Source locale")
        click(h, 919)
        assert "Aurore" in title(button(h, 405))
        print("OK · simulated visualizer and private source rejection")
        click(h, 29)
        write(h, 206, "Lagon")
        click(h, 591)
        first = read(profiles)["slots"][0]["look"]
        assert first["visual"] == 16 and first["audio_gains"] == [125, 0, 100]
        click(h, 876)
        assert read(profiles)["excluded"] == [0]
        click(h, 870)
        write(h, 206, "Lagon du soir")
        click(h, 592)
        p = read(profiles)
        assert p["slots"][0] == {"name": "Lagon du soir", "look": first}
        assert p["excluded"] == [0]
        click(h, 873)
        exported = wait_for(lambda: next(data.glob("*.prisme.json"), None))
        assert read(exported) == p["slots"][0]
        click(h, 876)
        assert not read(profiles).get("excluded")
        write(h, 206, "Lagon 2")
        click(h, 591)
        choose(h, 590, 1)
        assert "Lagon 2" in title(button(h, 155))
        print(
            "OK · rename, individual export, playback selection and profile search"
        )
        click(h, 26)
        click(h, 566)
        assert title(button(h, 205)) == "18:30"
        assert not macros.exists()
        click(h, 114)
        click(h, 118)
        before = read(macros)[0]["rules"][0]
        assert not before["enabled"] and before["trigger"] == "Clock"
        click(h, 565)
        write(h, 205, "25:77")
        click(h, 114)
        assert read(macros)[0]["rules"] == [before]
        write(h, 205, "23:45")
        click(h, 114)
        assert read(macros)[0]["rules"] == [dict(before, value="23:45")]
        click(h, 565)
        write(h, 205, "21:12")
        click(h, 569)
        assert read(macros)[0]["rules"][0]["value"] == "23:45"
        assert not visible(child(h, 569))
        refuse(h, 120, "Prisme · Macros")
        assert not read(macros)[0]["rules"][0]["enabled"]
        print(
            "OK · draft, validation, disabled rule retention and discard"
        )


def keyboard_cards(exe):
    with isolated(exe) as (h, _):
        resize(h, 950, 696)
        click(h, 25)
        initial = title(button(h, 540))
        assert not enabled(button(h, 401))
        for i, expected in [
            (2, "Mémoire"),
            (4, "Température GPU"),
            (3, "Carte graphique"),
        ]:
            key(button(h, 540), 0x30 + i)
            assert expected in title(button(h, 540)), title(button(h, 540))
        key(button(h, 540), 0x61)
        assert title(button(h, 540)) == initial and not enabled(button(h, 401))
        tool(h, "Audio")
        click(h, 908)
        assert "sélectionnée" in title(button(h, 908))
        assert "sélectionnée" not in title(button(h, 906))
        print("OK · sensor selection without changes and accessible audio palette")


def protect_name(exe):
    with tempfile.TemporaryDirectory(prefix="PrismeConsentement-") as folder:
        data = Path(folder) / "Prisme"
        data.mkdir()
        slots = [
            {"name": name, "look": {"scene": name}} for name in ("Camera", "Audio")
        ]
        path = data / "collections.json"
        path.write_text(
            json.dumps({"version": 1, "slots": [*slots, None]}), encoding="utf-8"
        )
        with isolated(exe, folder) as (h, _):
            click(h, 29)
            assert not child(h, 152)
            write(h, 206, "Mon brouillon")
            refuse(h, 155, "Prisme · Source locale")
            assert title(button(h, 206)) == "Mon brouillon"
            click(h, 20)
            assert "Ambiance écran" in title(button(h, 405))
        print("OK · hidden camera and audio rejection preserve input")


def protect_curve(exe):
    with isolated(exe) as (h, _):
        click(h, 24)
        wait_for(lambda: visible(child(h, 548)))
        click(h, 548)
        wait_for(lambda: visible(child(h, 541)) and enabled(child(h, 95)))
        click(h, 95)
        assert enabled(button(h, 98))
        current = title(button(h, 543))
        for pages in ((24,), (25, 24)):
            for page in pages:
                click(h, page)
            time.sleep(0.65)
            assert enabled(button(h, 98)) and current == title(button(h, 543)), pages
        refuse(h, 99, "Prisme · Cooling")
        assert enabled(button(h, 98))
        assert current == title(button(h, 543))
        click(h, 94)
        assert not enabled(button(h, 98))
        print("OK · navigation and replay rejection preserve the curve")


if __name__ == "__main__":
    workspace(Path(sys.argv[1]))
    keyboard_cards(Path(sys.argv[1]))
    protect_name(Path(sys.argv[1]))
    if "--profil-pc" in sys.argv:
        protect_curve(Path(sys.argv[1]))
