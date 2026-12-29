"""Exercise the native button, CLI calls and lab channel shutdown without a physical connection."""

import json
import subprocess
import sys
import time
from pathlib import Path

from studio_windows import button, click, isolated, send, title, visible, wait_for
from test_studio import details
from test_ui import show


def check(exe):
    with isolated(exe) as (h, _):

        def call(*args, ok=True):
            result = subprocess.run(
                [str(exe.resolve()), "--api", *args],
                capture_output=True,
                check=False,
                timeout=5,
                creationflags=subprocess.CREATE_NO_WINDOW,
            )
            response = json.loads(result.stdout)
            assert not result.stderr
            assert (result.returncode == 0) == ok, (args, response)
            assert (response.get("ok") is True) == ok
            if not ok:
                assert set(response) == {"error"}
            return response

        call("status", ok=False)
        click(h, 176)
        click(h, 580)
        assert "Activé" in title(button(h, 580))
        status = call("status")
        assert status["brightness"] == 100 and not status["paused"]
        scenes = call("scenes")["scenes"]
        assert len(scenes) == 250 and len({s["name"] for s in scenes}) == len(scenes)
        assert not {s["index"] for s in scenes} & {0, 12, 13, 14, 15, 16}
        print(f"OK · catalog of {len(scenes)} synthetic scenes", flush=True)
        for args in [
            ("scene", "Caméra"),
            ("scene", "12"),
            ("brightness", "120"),
            ("color", "0000"),
            ("start",),
            ("fan",),
            ("resume",),
        ]:
            call(*args, ok=False)
        assert call("scene", "aurore boréale")["scene"]["index"] == 1
        time.sleep(0.25)
        assert "Aurore boréale" in details(h)
        assert call("color", "ff3399")["scene"]["index"] == 4
        time.sleep(0.25)
        click(h, 20)
        wait_for(lambda: "#FF3399" in title(button(h, 56)))
        show(h, 6)
        wait_for(lambda: not visible(h))
        assert call("brightness", "21")["brightness"] == 21
        time.sleep(0.25)
        assert call("status")["brightness"] == 21
        assert call("pause")["paused"]
        time.sleep(0.45)
        assert call("status")["paused"]
        call("color", "ffffff", ok=False)
        send(h, 0x8004, 1, 0x202)
        wait_for(lambda: visible(h))
        click(h, 176)
        click(h, 580)
        call("status", ok=False)
        print(
            "OK · private source rejection, colors and brightness, background pause and API shutdown"
        )
    print("OK · lab stopped")


if __name__ == "__main__":
    check(Path(sys.argv[1]))
