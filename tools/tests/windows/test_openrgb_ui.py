"""Exercise the SDK server from Devices. The Windows lab never syncs."""

import sys
from pathlib import Path

from studio_windows import (
    button,
    child,
    click,
    enabled,
    exists,
    find,
    isolated,
    popup,
    post,
    process,
    resize,
    title,
    visible,
    wait_for,
)
from test_openrgb import sdk
from test_studio import no_frames


def verify(h, expected):
    click(h, 958)

    def status():
        value = title(button(h, 959))
        return value if expected in value and enabled(button(h, 958)) else None

    try:
        return wait_for(status)
    except TimeoutError as exc:
        raise AssertionError((expected, title(button(h, 959)))) from exc


def choose_temporary_mapping(h, selection):
    first = popup(h, 961)
    entry = button(first, 10)
    assert "USB & Light" in title(entry) and "64 LED" in title(entry)
    assert not (child(first, 11) and visible(child(first, 11)))
    assert post(entry, 0xF5, 0, 0)
    wait_for(lambda: not exists(first))
    second = wait_for(lambda: find("PrismeStudioPicker", None))
    assert process(second) == process(h)
    assert post(button(second, 10 + selection), 0xF5, 0, 0)
    wait_for(lambda: not exists(second))


def check(exe):
    with isolated(exe) as (h, _):
        resize(h, 950, 696)
        with sdk("unused"):
            click(h, 23)
            assert not enabled(button(h, 86))
            assert "Non vérifié" in title(button(h, 959))
            assert no_frames(h)
        for case, message in [
            ("offline", "hors ligne"),
            ("empty", "Aucune cible"),
            ("malformed", "incompatible"),
            ("gpu", "1 cible  ·  2 LED"),
            ("compatible", "Conflit USB"),
            ("dedicated", "3 cibles  ·  22 LED"),
        ]:
            with sdk(case):
                text = verify(h, message)
            assert bool(enabled(button(h, 86))) == (case in ("dedicated", "gpu")), text
            if case == "gpu":
                label = title(button(h, 846))
                assert "EVGA RTX 3080" in label and "2 LED" in label, label
                click(h, 846)
                assert "3080" in title(button(h, 440))
                click(h, 23)
            print(f"OK · {case} · {text}", flush=True)
            if case == "compatible":
                click(h, 10)
                assert enabled(button(h, 86))
                click(h, 10)
                assert not enabled(button(h, 86))
        with sdk("unused"):
            click(h, 86)
            assert "Activé" in title(button(h, 86))
            click(h, 20)
            click(h, 23)
            assert "Activé" in title(button(h, 86))
            assert no_frames(h)
        with sdk("offline"):
            verify(h, "hors ligne")
            assert enabled(button(h, 86)), (
                "Clearing a selection must work offline."
            )
            click(h, 86)
            assert not enabled(button(h, 86))
        with sdk("direct"):
            verify(h, "Choisir un appareil")
            assert not enabled(button(h, 86))
            choose_temporary_mapping(h, 1)
            wait_for(lambda: "Conflit USB" in title(button(h, 959)))
            assert not enabled(button(h, 86))
            click(h, 10)
            wait_for(lambda: "1 cible  ·  64 LED" in title(button(h, 959)))
            assert enabled(button(h, 86))
            choose_temporary_mapping(h, 0)
            wait_for(lambda: not enabled(button(h, 86)))
        assert no_frames(h)
        print("OK · separate verification and selection, no color writes")


if __name__ == "__main__":
    check(Path(sys.argv[1]))
