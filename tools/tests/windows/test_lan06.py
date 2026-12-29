"""Check the LAN editor in the isolated studio. Never enable a network output."""

import sys
from pathlib import Path

from studio_windows import (
    button,
    choose,
    click,
    enabled,
    hit,
    isolated,
    resize,
    title,
    write,
)


def lan_editor(exe):
    with isolated(exe, language="en") as (h, data):
        click(h, 23)
        resize(h, 950, 696)
        click(h, 5800)
        assert "Devices" in title(button(h, 5800))
        for control in (5801, 5802, 5803):
            assert not enabled(button(h, control))
        assert "Govee" in title(button(h, 5802))
        for row in (5810, 5820, 5830, 5840):
            assert "WLED" in title(hit(h, row)[0])
            assert not enabled(button(h, row + 5))
        # Reserved test-network address. The lab cannot start any output.
        write(h, 5811, "192.0.2.12")
        write(h, 5812, "120")
        choose(h, 5810, 1)
        choose(h, 5813, 1)
        click(h, 5814)
        assert "DDP" in title(button(h, 5810))
        assert "Outline" in title(button(h, 5813))
        assert "On" in title(button(h, 5814))
        assert "WLED" in title(button(h, 5820))
        assert "Off" in title(button(h, 5824))
        assert not enabled(button(h, 5815))
        click(h, 5800)
        hit(h, 840)
        click(h, 5800)
        assert title(button(h, 5811)) == "192.0.2.12"
        assert title(button(h, 5812)) == "120"
        assert not enabled(button(h, 5815))
        for path in data.glob("*.json"):
            assert b"192.0.2.12" not in path.read_bytes()
    print("OK · per-output LAN editor, private fields and disabled lab transmission")


if __name__ == "__main__":
    lan_editor(Path(sys.argv[1]))
