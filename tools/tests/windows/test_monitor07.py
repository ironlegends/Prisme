"""Exercise dashboard layout and profile persistence on the isolated studio-lab."""

import ctypes as ct
import json
import sys
from ctypes import wintypes as wt
from pathlib import Path
from tempfile import TemporaryDirectory

from studio_windows import (
    box,
    button,
    choose,
    click,
    drag,
    enabled,
    get_dpi,
    isolated,
    number,
    point_to_screen,
    resize,
    title,
    write,
)
from test_ui import client_bgrx, wait_for


def verify(h, expected):
    for n, label in expected.items():
        actual = title(button(h, n))
        assert label in actual, (n, label, actual)


def card(h, index):
    # The preset and clear buttons mark the edges of the card row.
    origin = wt.POINT(0, 0)
    assert point_to_screen(h, ct.byref(origin))
    left, _, _, bottom = box(button(h, 830))
    right = box(button(h, 104))[2]
    x = left + (right - left) * (index + 0.5) / 4
    return round(x - origin.x), round(bottom - origin.y + 48 * get_dpi(h) / 96)


def exercise(exe):
    with TemporaryDirectory(prefix="PrismeCards-") as folder:
        root = Path(folder)
        with isolated(exe, root, language="en") as (h, data):
            resize(h, 950, 696)
            click(h, 25)
            verify(h, {348: "Off", 540: "CPU", 6304: "Off", 6305: "Off"})
            assert not enabled(button(h, 6306))
            click(h, 6301)
            verify(h, {540: "Prisme CPU"})
            click(h, 6304)
            click(h, 6305)
            number(h, 6306, "2.5")
            verify(h, {6304: "On", 6305: "On", 6306: "2.5 %"})
            click(h, 6307)
            wait_for(lambda: client_bgrx(h)[2].count(bytes([162, 145, 255])) > 250)
            choose(h, 547, 1)
            click(h, 343)
            drag(h, card(h, 0), card(h, 3))
            verify(h, {540: "Prisme CPU", 6306: "2.5 %"})
            click(h, 6300)
            verify(h, {6304: "Off", 6305: "Off", 348: "Off"})
            click(h, 6301)
            verify(h, {540: "Memory", 6304: "On", 6305: "Off"})
            drag(h, card(h, 3), card(h, 3))
            verify(h, {540: "Prisme CPU", 6306: "2.5 %"})
            click(h, 29)
            write(h, 206, "Dashboard example")
            click(h, 591)
            wait_for((data / "collections.json").is_file)
            cfg = json.loads((data / "collections.json").read_bytes())["slots"][0][
                "look"
            ]["dashboard"]
            assert cfg["page"] == 1 and cfg["window"] == 3 and cfg["compact"]
            assert cfg["items"] == ["Ram", "PrismeRam", "Cpu", "PrismeCpu"]
            assert cfg["limits"] == [0, 0, 0, 25]
            assert "watch" not in cfg and "monitor_background" not in cfg
        with isolated(exe, root, language="en") as (h, _):
            resize(h, 1344, 836)
            click(h, 29)
            choose(h, 590, 0)
            click(h, 25)
            verify(h, {6304: "On", 348: "Off"})
            drag(h, card(h, 3), card(h, 0))
            verify(h, {540: "Prisme CPU", 6305: "On", 6306: "2.5 %"})
            click(h, 350)
            verify(h, {540: "Prisme CPU", 6305: "Off", 6304: "Off", 348: "Off"})
            click(h, 6300)
            verify(h, {540: "CPU", 6305: "Off"})
    print(
        "OK · dashboard pages, compact layout, local visual alert and drag at both sizes"
    )


if __name__ == "__main__":
    exercise(Path(sys.argv[1]))
