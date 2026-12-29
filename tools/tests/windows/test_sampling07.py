"""Win32 coverage for screen assignment, calibration and LED editing on the isolated lab."""

from argparse import ArgumentParser
from pathlib import Path

from studio_windows import (
    button,
    child,
    choose,
    click,
    enabled,
    hit,
    isolated,
    key,
    number,
    resize,
    title,
    visible,
    wait_for,
    write,
)
from test_placement import value
from test_studio import details


def generated_view(h, captures, name):
    if captures:
        from test_cooling import snapshot

        captures.mkdir(exist_ok=True, parents=True)
        snapshot(h, captures, name, prefix="")


def pigments(h, captures):
    for n in [56, 57, 407, 408, 410, 411, *range(6200, 6206)]:
        hit(h, n)
    for n in range(6200, 6206):
        assert title(button(h, n)).startswith("Color A" if n < 6203 else "Color B")
    generated_view(h, captures, "lighting-small")
    resize(h, 1344, 836)
    generated_view(h, captures, "lighting")
    original = title(button(h, 57))
    click(h, 6200, 0.855, 0.5)
    assert value(h, 6200) == "90°", value(h, 6200)
    click(h, 6200)
    write(h, 208, "240")
    key(button(h, 208), 13)
    number(h, 6201, 100)
    number(h, 6202, 0)
    assert "#000000" in title(button(h, 56)), title(button(h, 56))
    number(h, 6202, 100)
    assert "#0000FF" in title(button(h, 56)), title(button(h, 56))
    assert title(button(h, 57)) == original
    click(h, 401)
    assert "#000000" in title(button(h, 56))
    click(h, 402)
    assert "#0000FF" in title(button(h, 56))
    choose(h, 407, 0)
    resize(h, 950, 696)


def check(exe, captures, dual):
    with isolated(exe, language=None, strip=True) as (h, folder):
        resize(h, 950, 696)
        assert not visible(child(h, 19))
        for i in (406, 921, 5220):
            hit(h, i)
        click(h, 5220)
        for i in (440, *range(5221, 5229)):
            hit(h, i)
        assert not enabled(button(h, 5228))
        number(h, 5227, -26)
        assert value(h, 5227) == "-26 %", value(h, 5227)
        number(h, 5224, 141)
        assert value(h, 5224) == "141 ms", value(h, 5224)
        choose(h, 5225, 1)
        assert "320 × 200" in title(button(h, 5225))
        click(h, 5226)
        assert "On" in title(button(h, 5226)), title(button(h, 5226))
        choose(h, 5222, 1 if dual else 0)
        assert enabled(button(h, 5228))
        assert "Off" in title(button(h, 5223))
        assert ("Screen 2" if dual else "Screen 1") in title(button(h, 5222))
        choose(h, 440, 1)
        assert value(h, 5224) == "0 ms"
        assert "On" in title(button(h, 5223))
        choose(h, 440, 0)
        assert value(h, 5224) == "141 ms"
        click(h, 5228)
        assert not enabled(button(h, 5228))
        click(h, 5223)
        assert "On" in title(button(h, 5223))
        click(h, 5221)
        assert not visible(child(h, 5224))
        click(h, 920)
        click(h, 21)
        click(h, 1001)
        click(h, 20)
        wait_for(lambda: "Northern" in title(button(h, 405)))
        pigments(h, captures)
        click(h, 22)
        click(h, 5220)
        generated_view(h, captures, "sources-small")
        resize(h, 1344, 836)
        generated_view(h, captures, "sources")
        click(h, 5221)
        click(h, 423)
        click(h, 5240)
        for i in (453, 454, 461, *range(5240, 5248)):
            hit(h, i)
        assert not visible(child(h, 462))
        number(h, 5241, 75)
        number(h, 5244, "1.68")
        assert value(h, 5241) == "75 %"
        assert value(h, 5244) == "1.68"
        click(h, 5247)
        assert value(h, 5244) == "1.00"
        click(h, 5246)
        generated_view(h, captures, "led-trim")
        click(h, 5245)
        assert value(h, 5244) == "1.00" and value(h, 5241) == "100 %"
        click(h, 401)
        assert value(h, 5244) == "1.68"
        click(h, 453)
        hit(h, 462)
        click(h, 424)
        generated_view(h, captures, "placement")
        click(h, 943)
        for i in range(3, 9):
            hit(h, 6400 + i)
            hit(h, 6420 + i)
        click(h, 6404)
        assert "ARGB · 2" in title(button(h, 440))
        generated_view(h, captures, "channels")
        resize(h, 950, 696)
        for i in range(3, 9):
            hit(h, 6400 + i)
            hit(h, 6420 + i)
        generated_view(h, captures, "channels-small")
        click(h, 945)
        assert not visible(child(h, 6404))
        click(h, 6414)
        assert "Vengeance Pro · B" in title(button(h, 440))
        click(h, 945)
        assert not visible(child(h, 6414))
        click(h, 5220)
        hit(h, 5229)
        click(h, 5229)
        wait_for(lambda: not visible(child(h, 5229)))
        click(h, 5221)
        click(h, 920)
        wait_for(lambda: "Screen ambience" in title(button(h, 405)))
        assert "Screen 1" in title(button(h, 406)) or "Screen 2" in title(
            button(h, 406)
        )
        assert not visible(child(h, 19))
        details(h)
        assert not (folder / "langue.txt").exists()
    print(
        "OK · per-zone source, revoke, 320 × 200, HDR preference, delay, LED correction and undo"
    )


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("Assertions required")
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("exe", type=Path)
    parser.add_argument("--captures", type=Path)
    parser.add_argument("--dual-screen", action="store_true")
    args = parser.parse_args()
    check(args.exe, args.captures, args.dual_screen)
