"""Layouts and device shortcuts in an isolated session."""

import json
import sys
import tempfile
from pathlib import Path

from studio_windows import (
    button,
    choose,
    click,
    enabled,
    hit,
    isolated,
    number,
    resize,
    title,
    write,
)
from test_ui import child, visible, wait_for


def plan_roundtrip(exe):
    with tempfile.TemporaryDirectory(prefix="PrismePlans-") as td:
        with isolated(exe, td, strip=True) as (h, data):
            resize(h, 1000, 708)
            click(h, 928)
            click(h, 477)
            hit(h, 461)
            choose(h, 440, query="Govee")
            click(h, 458)
            click(h, 20)
            click(h, 478, 0.79, 0.7)
            assert "Segment 2" in title(button(h, 441))
            click(h, 401)
            click(h, 20)
            click(h, 478, 0.79, 0.7)
            assert "Segment 9" in title(button(h, 441))
            click(h, 428)
            hit(h, 429)
            choose(h, 890, 4)
            choose(h, 891, 2)
            click(h, 429)
            choose(h, 440, query="BlackWidow")
            number(h, 442, 28)
            click(h, 427)
            number(h, 400, 65)
            click(h, 403)
            assert not enabled(button(h, 812))
            write(h, 209, "Le cinéma")
            click(h, 813)
            path = data / "plans.json"
            saved = wait_for(lambda: path.read_bytes() if path.exists() else None)
            plan = json.loads(saved)["plans"][0]
            assert plan["name"] == "Le cinéma" and plan["level"] == 65
            assert plan["mirrored"] == ["keyboard"]
            assert "scene" not in plan and "mode" not in plan
            write(h, 209, " Le CINÉMA ")
            click(h, 813)
            assert path.read_bytes() == saved
            click(h, 816)
            hit(h, 442)
            print(
                "OK · device shortcuts, selection, layout and duplicate", flush=True
            )
        with isolated(exe, td, strip=True) as (h, data):
            choose(h, 405, query="Aurore boréale")
            click(h, 22)
            click(h, 479)
            assert "Le cinéma" in title(button(h, 811))
            click(h, 812)
            click(h, 816)
            assert "28" in title(button(h, 442))
            assert "65 %" in title(button(h, 400))
            click(h, 20)
            assert "Aurore" in title(button(h, 405))
            click(h, 401)
            assert "100 %" in title(button(h, 400))
        print("OK · restart, scene-independent geometry and cancellation", flush=True)
        path.write_bytes(b"{}")
        with isolated(exe, td, strip=True) as (h, _):
            click(h, 22)
            click(h, 479)
            assert not visible(child(h, 813))
            assert path.read_bytes() == b"{}"
        print("OK · unreadable file preserved and sessions closed", flush=True)


if __name__ == "__main__":
    plan_roundtrip(Path(sys.argv[1]))
