"""Compare two synthetic layouts in the isolated Win32 lab, with outputs off.

Use --profil-pc to also visit the live read-only comparison. This test never
confirms a live import and prints no profile values.
"""

import argparse
import json
from pathlib import Path
from tempfile import TemporaryDirectory

from studio_windows import (
    button,
    child,
    choose,
    click,
    enabled,
    isolated,
    resize,
    title,
    visible,
    wait_for,
)
from test_settings import confirm


def fixture(x):
    return {
        "version": 1,
        "profile": {
            "fps": 72,
            "display": 0,
            "brightness": 67,
            "smoothing": 0,
            "blur": 3,
            "warnings": [],
            "zones": {
                "keyboard": {
                    "x": x,
                    "y": 22,
                    "sx": 2,
                    "sy": 3,
                    "degrees": 0,
                    "enabled": True,
                    "count": 0,
                }
            },
        },
        "archive": {
            "effects": [
                {
                    "selected": True,
                    "kind": "Screen",
                    "color": None,
                    "favorite": True,
                    "corrections": [10, 20, 30, 40],
                    "previous": False,
                    "settings": {
                        "motion_smoothing": 0,
                        "blur_amount": 3,
                        "picture_mode": "HD",
                        "audio_reactive": True,
                    },
                }
            ],
            "settings": {
                "video": {"display": 0, "framerate": 72},
                "layouts": {"brightness": 67},
                "Macroblocks": {"KeyboardHookAllowed": True},
                "UI": {"Locale": "fr_CA"},
            },
            "devices": [{"settings": {"endpoint": 0, "hue": -40}, "channels": {}}],
            "endpoints": [{"position.x": x, "position.y": 22}],
            "links": {"keyboard": {"device": 0, "endpoint": 0}},
            "layout_named": False,
            "device_views": [],
            "layout_views": [{"endpoint": 0, "hidden": False}],
            "curves": [],
            "fans": [],
            "skipped": {},
        },
    }


def exercise(exe, live):
    with TemporaryDirectory(prefix="PrismeComparison-") as td:
        data = Path(td) / "Prisme"
        data.mkdir()
        target = data / "signalrgb.json"
        named = data / "signalrgb-copy-01.json"
        current = json.dumps(fixture(6)).encode()
        candidate = json.dumps({"name": "B", "snapshot": fixture(75)}).encode()
        target.write_bytes(current)
        named.write_bytes(candidate)
        with isolated(exe, td, language=None) as (h, root):
            resize(h, 950, 696)
            click(h, 176)
            assert "English" in title(button(h, 4200))
            if live:
                click(h, 4911)
                button(h, 4917)
                click(h, 4216)
                assert target.read_bytes() == current
            click(h, 4900)
            click(h, 4912)
            assert not enabled(button(h, 4915))
            click(h, 4916)
            assert enabled(button(h, 4915))
            click(h, 4918)
            assert not enabled(button(h, 4915))
            click(h, 4918)
            choose(h, 4914, 3)
            assert "Layout" in title(button(h, 4914))
            choose(h, 4919, 1)  # Short menu, Exact follows Show all.
            assert "Exact" in title(button(h, 4919))
            confirm(h, 4917, False)
            assert target.read_bytes() == current
            # A change outside the application must invalidate the review.
            named.write_bytes(
                json.dumps({"name": "B", "snapshot": fixture(19)}).encode()
            )
            confirm(h, 4917, True)
            assert enabled(button(h, 4917))
            assert target.read_bytes() == current
            click(h, 4216)
            named.write_bytes(candidate)
            click(h, 4912)
            resize(h, 1344, 836)
            confirm(h, 4917, True)
            wait_for(lambda: enabled(button(h, 4210)))
            assert (
                json.loads(target.read_bytes())["profile"]["zones"]["keyboard"]["x"]
                == 75
            )
            assert named.read_bytes() == candidate
            click(h, 4913)
            button(h, 4914)
            assert not visible(child(h, 4917))
            click(h, 4216)
            click(h, 4216)
            assert "English" in title(button(h, 4200))
            assert "Off" in title(button(h, 580))
            assert not (root / "langue.txt").exists()
    print("Compared, cancelled, rejected a stale copy and loaded a reviewed layout.")


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("Assertions required.")
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("exe", type=Path)
    parser.add_argument("--profil-pc", action="store_true")
    args = parser.parse_args()
    exercise(args.exe, args.profil_pc)
