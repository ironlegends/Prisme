"""Exercise layout gestures on the PC profile in PrismeLabIsolated only."""

import sys
from pathlib import Path

from studio_windows import (
    button,
    choose,
    click,
    drag,
    enabled,
    hit,
    isolated,
    key,
    number,
    resize,
    send,
    title,
    wait_for,
)
from test_studio import details, no_frames


def value(h, n):
    return title(button(h, n)).split("·")[-1].strip()


def check(exe):
    with isolated(exe, strip=True) as (h, _):
        resize(h, 1440, 900)
        choose(h, 405, query="Aurore boréale")
        assert "Aurore" in details(h)
        # The value is at the top of the control. The slider spans the full width.
        c, p = hit(h, 411, 0.91, 0.8)
        _, q = hit(h, 411, 0.27, 0.8)
        send(c, 0x201, 1, p)
        send(c, 0x200, 1, q)
        send(c, 0x202, 0, q)
        assert int(value(h, 411).split()[0]) in range(22, 27), value(h, 411)
        number(h, 411, 56)
        assert value(h, 411) == "56 %"
        click(h, 23)
        click(h, 840)
        assert "BlackWidow" in title(button(h, 440))
        assert "Activé" in title(button(h, 450))
        assert "Désactivé" in title(button(h, 448))
        for n in [*range(940, 948), *range(950, 958)]:
            hit(h, n)
        # A small centered layout lets us test handles independently of imported positions.
        for n, number_value in [
            (443, 160),
            (444, 48),
            (930, 160),
            (931, 100),
            (442, 0),
        ]:
            number(h, n, number_value)
        x, y = 670, 339
        drag(h, (x, y), (x + 57, y - 29))
        assert value(h, 930) == "180" and value(h, 931) == "90", (
            value(h, 930),
            value(h, 931),
        )
        click(h, 401)
        assert value(h, 930) == "160" and value(h, 931) == "100"
        drag(h, (x, y - 111), (x + 111, y))
        assert value(h, 442) == "90°", value(h, 442)
        click(h, 401)
        drag(h, (x + 229, y + 69), (x + 175, y + 52))
        assert 120 <= int(value(h, 443)) <= 124, value(h, 443)
        assert 35 <= int(value(h, 444)) <= 38, value(h, 444)
        click(h, 401)
        drag(h, (x - 180, y - 82), (x - 151, y - 82))
        assert value(h, 930) == "170", "Drag by the label"
        click(h, 401)
        click(h, 933)
        number(h, 445, 45)
        assert value(h, 445) == "45°"
        click(h, 933)
        click(h, 423)
        click(h, 924)
        assert "BlackWidow" in title(button(h, 440))
        click(h, 924)
        assert "BlackWidow" in title(button(h, 840))
        print(
            "OK · input, dragging, rotation, corners, label, hue, cancellation and back",
            flush=True,
        )
        click(h, 845)
        assert "Govee" in title(button(h, 947))
        click(h, 463)
        orig = (value(h, 930), value(h, 931))
        number(h, 930, 2)
        number(h, 931, 3)
        assert (value(h, 930), value(h, 931)) == ("2", "3")
        click(h, 464)
        assert (value(h, 930), value(h, 931)) != ("2", "3")
        click(h, 463)
        assert value(h, 930) == "2"
        click(h, 74)
        assert (value(h, 930), value(h, 931)) == orig
        key(h, 27)
        assert "Choisir un appareil" in title(button(h, 440))
        assert not enabled(button(h, 930))
        click(h, 947)
        key(h, 46)
        assert not enabled(button(h, 930))
        assert "Afficher" in title(button(h, 957))
        click(h, 957)
        assert enabled(button(h, 930))
        key(h, 116)
        wait_for(lambda: no_frames(h))
        print(
            "OK · ten Govee segments, Escape, Delete and F5 without taking control",
            flush=True,
        )
        resize(h, 950, 696)
        click(h, 943)
        click(h, 6405)
        assert "Masquer" in title(button(h, 6425))
        click(h, 6425)
        assert "Afficher" in title(button(h, 6425))
        click(h, 6405)
        assert "Chroma ARGB · 3" in title(button(h, 440))
        click(h, 932)
        assert "Tout masquer" in title(button(h, 932))
        click(h, 932)
        assert "Tout afficher" in title(button(h, 932))
        assert not enabled(button(h, 930))
        click(h, 940)
        assert enabled(button(h, 930))
        assert "BlackWidow" in title(button(h, 440))
        click(h, 428)
        click(h, 429)
        click(h, 450)
        assert "Activé" in title(button(h, 450))
        assert no_frames(h)
        print(
            "OK · channel selection, hiding, grouping and isolation in a compact window"
        )


if __name__ == "__main__":
    check(Path(sys.argv[1]))
