"""Exercise the native macro editor with isolated files and no global shortcuts."""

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
    number,
    resize,
    title,
    write,
)
from test_ui import wait_for


def read(path):
    return json.loads(path.read_bytes())


def macros(exe):
    with tempfile.TemporaryDirectory(prefix="PrismeMacros-") as root:
        with isolated(exe, root, language=None) as (h, data):
            path = data / "macros.json"
            resize(h, 950, 696)
            click(h, 26)
            click(h, 566)
            assert title(button(h, 205)) == "18:30"
            click(h, 5401)
            assert "Step 2 of 2" in title(button(h, 5400))
            choose(h, 561, query="Brightness 30%")
            number(h, 5408, 74)
            number(h, 5405, 1500)
            number(h, 5406, 2)
            choose(h, 5407, 2)
            click(h, 5402)
            click(h, 5403)
            assert "1500 ms" in title(button(h, 5405))
            assert not path.exists()
            click(h, 114)
            wait_for(path.is_file)
            first = read(path)[0]["rules"][0]
            assert first["action"] == "Next"
            assert first["program"]["repeat"] == 2
            assert first["program"]["then"] == [
                {"action": {"Level": 74}, "delay_ms": 1500, "condition": "PlaylistOff"}
            ]
            assert not enabled(button(h, 119))
            click(h, 115)
            click(h, 119)
            assert enabled(button(h, 5409))
            click(h, 5409)
            assert not enabled(button(h, 5409))
            initial = title(button(h, 400))
            time.sleep(1.8)
            assert title(button(h, 400)) == initial
            click(h, 115)
            click(h, 565)
            choose(h, 5400, 1)
            assert "74 %" in title(button(h, 5408))
            click(h, 5404)
            click(h, 569)
            assert read(path)[0]["rules"] == [first]
            click(h, 5410)
            assert not enabled(button(h, 114))
            assert not enabled(button(h, 5417))
            click(h, 5418)
            assert read(path)[0]["rules"] == [first]
            click(h, 5421)
            assert not enabled(button(h, 5426))
            write(h, 5422, "Evening")
            click(h, 5423)
            wait_for(lambda: read(path)[0]["name"] == "Evening")
            assert read(path)[0]["name"] == "Evening"
            click(h, 5420)
            export = wait_for(lambda: next(data.glob("*.prisme-macros.json"), None))
            assert read(export) == read(path)
            choose(h, 5419, 0)
            wait_for(lambda: len(read(path)) == 2)
            assert read(path)[1]["rules"] == [dict(first, enabled=False)]
            assert not enabled(button(h, 115))
            assert not enabled(button(h, 119))
            before = path.read_bytes()
            export.write_text('[{"rules": [], "run": "unknown"}]', encoding="utf-8")
            choose(h, 5419, 0)
            assert path.read_bytes() == before
        with isolated(exe, root, language=None) as (h, data):
            click(h, 26)
            assert "Evening" in title(button(h, 562))
            assert not enabled(button(h, 119))
            assert (data / "macros.json").read_bytes() == before
    print("OK · timed macros, stop, edit, recording consent, layers and guarded import")


if __name__ == "__main__":
    macros(Path(sys.argv[1]))
