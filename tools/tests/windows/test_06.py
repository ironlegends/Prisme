"""Native tests for layer programs, immersive calibration and private file dialogs."""
from pathlib import Path
import ctypes as ct
import json
import sys
import time

from studio_windows import (
    button, child, choose, click, drag, enabled, hit, isolated, number, resize, title,
    visible, wait_for, top_popup, process, exists, post, send, children, u, PTR, define,
)
from test_placement import value


def calibration(h):
    click(h, 23)
    assert title(button(h, 473)) == "Off · Selected", title(button(h, 473))
    click(h, 840)
    click(h, 933)
    for n in [*range(5200, 5206), *range(5210, 5216), 445, 446, 447]:
        hit(h, n)
    assert not enabled(button(h, 5204))
    number(h, 5200, 76)
    assert value(h, 5200) == "76 %"
    number(h, 5203, "2.25")
    assert value(h, 5203) == "2.25"
    click(h, 401)
    assert value(h, 5203) == "1.00"
    click(h, 402)
    assert value(h, 5203) == "2.25"
    click(h, 5204)
    assert value(h, 5200) == "100 %" and value(h, 5203) == "1.00"
    wait_for(lambda: enabled(button(h, 5211)))
    click(h, 5211)
    wait_for(lambda: child(h, 5206) and visible(child(h, 5206)))
    click(h, 5206)
    wait_for(lambda: not visible(child(h, 5206)))
    click(h, 5215)
    wait_for(lambda: visible(child(h, 5206)))
    # Reopen the inspector before checking Stop, since deselection hides it.
    from time import monotonic

    def stopped(started):
        wait_for(lambda: not visible(child(h, 5206)))
        assert monotonic() - started < 2, "Check cancellation before automatic expiry"

    started = monotonic()
    drag(h, (125, 115), (125, 115))
    assert not enabled(button(h, 933))
    click(h, 940)
    hit(h, 5205)
    stopped(started)
    click(h, 5215)
    wait_for(lambda: visible(child(h, 5206)))
    started = monotonic()
    click(h, 428)
    hit(h, 429)
    stopped(started)
    click(h, 429)
    click(h, 5215)
    wait_for(lambda: visible(child(h, 5206)))
    # A reference never survives a change of zone.
    started = monotonic()
    choose(h, 440, 1)
    stopped(started)
    click(h, 5205)
    assert enabled(button(h, 930))
    print("OK · per-zone gamma, undo, reset and simulated patterns", flush=True)


def animation(h):
    choose(h, 923, 0)
    hit(h, 5600)
    assert not enabled(button(h, 5601))
    click(h, 480)
    assert enabled(button(h, 5601))
    click(h, 5602)
    for n in range(5640, 5643):
        hit(h, n)
    click(h, 5640)
    for n in (5603, 5604, 5605, 5606, 5607, 5608, 5609, 5614, 5615, 5616, 5617):
        hit(h, n)
    assert "Pulse" in title(button(h, 5605))
    number(h, 5609, "3.125")
    assert value(h, 5609).startswith("3.125")
    number(h, 5607, 25)
    number(h, 5608, 80)
    number(h, 5614, 15)
    choose(h, 5615, 1)
    click(h, 5616)
    assert not enabled(button(h, 5622))
    assert not enabled(button(h, 5625))
    click(h, 5624)
    number(h, 5622, 68)
    number(h, 5623, 82)
    assert value(h, 5622) == "68 %" and value(h, 5623) == "82 %"
    # The client is 950 × 696. One drag must create exactly one undo step.
    drag(h, (824, 166), (712, 220))
    assert 23 <= int(value(h, 5622).split()[0]) <= 27
    assert 48 <= int(value(h, 5623).split()[0]) <= 52
    click(h, 401)
    assert value(h, 5622) == "68 %" and value(h, 5623) == "82 %"
    click(h, 5620)
    assert not enabled(button(h, 5620))
    click(h, 5621)
    assert value(h, 5622) == "68 %"
    click(h, 5625)
    click(h, 5626)
    for _ in range(3):
        click(h, 5604)
    assert not enabled(button(h, 5604))
    click(h, 5610)
    assert value(h, 5607) == "25 %" and value(h, 5608) == "80 %"
    choose(h, 5605, 3)
    assert not visible(child(h, 5609))
    choose(h, 5606, 2)
    click(h, 5617)
    assert enabled(button(h, 5604))
    click(h, 5603)
    click(h, 492)
    click(h, 5602)
    assert visible(button(h, 5612))
    click(h, 5603)
    print("OK · envelopes, points, timing, limits and copy", flush=True)


def file_entry(dlg):
    # The legacy open dialog exposes cmb13. Newer shell dialogs nest an Edit
    # in a ComboBox. Set only a unique, visible file field in our lab process.
    for n in (1148, 1152):
        v = child(dlg, n)
        if v and visible(v) and process(v) == process(dlg):
            return v
    callback = ct.WINFUNCTYPE(ct.c_int, PTR, PTR)
    enum = define(u, "EnumChildWindows", ct.c_int, PTR, callback, PTR)
    get_class = define(u, "GetClassNameW", ct.c_int, PTR, ct.c_wchar_p, ct.c_int)
    parent = define(u, "GetParent", PTR, PTR)
    matches = []

    def name(h):
        buf = ct.create_unicode_buffer(100)
        get_class(h, buf, len(buf))
        return buf.value

    @callback
    def inspect(h, _):
        if (visible(h) and children(h) == 1001 and process(h) == process(dlg)
                and name(h) == "Edit" and name(parent(h)) == "ComboBox"):
            matches.append(h)
        return 1

    enum(dlg, inspect, 0)
    return matches[0] if len(matches) == 1 else None


def exchange(h, control, filename, confirm=None):
    def dialog():
        item = top_popup(h)
        if item and item != h and process(item) == process(h) and visible(item):
            return item
        return None

    click(h, control)
    dlg = wait_for(dialog)
    assert title(dlg).startswith("Prisme · "), title(dlg)
    field = wait_for(lambda: file_entry(dlg))
    buf = ct.create_unicode_buffer(str(filename))
    assert send(field, 12, 0, ct.addressof(buf))
    time.sleep(0.1)
    assert post(button(dlg, 1), 0xF5, 0, 0)
    wait_for(lambda: not exists(dlg))
    if confirm is not None:
        notice = wait_for(dialog)
        assert title(notice) == "Prisme · " + confirm, title(notice)
        assert post(button(notice, 6), 0xF5, 0, 0)
        wait_for(lambda: not exists(notice))
    wait_for(lambda: enabled(h))
    time.sleep(0.16)


def files(h, root):
    examples = Path(__file__).resolve().parents[3] / "examples"
    choose(h, 923, 0)
    pack = examples / "Dawn.prisme-fx.json"
    exchange(h, 5600, pack, "FX")
    target = root / "Éclairage de test.prisme-fx.json"
    exchange(h, 5601, target)
    data = json.loads(target.read_text(encoding="utf8"))
    assert data["format"] == "prisme.fx.v1"
    assert [layer["art"] for layer in data["layers"]] == ["Dusk", "Ribbon"]
    assert data["layers"][0]["links"][0]["keys"][1] == [45, 24]
    print("OK · native imports, confirmations, file extensions, UTF-8 and exports", flush=True)


def check(exe):
    with isolated(exe, language=None) as (h, root):
        resize(h, 950, 696)
        assert not (root / "langue.txt").exists()
        from test_studio import details
        report = details(h)
        for label in ("Smoothing ", "LED blur ", "Brightness "):
            assert label in report, report
        click(h, 21)
        click(h, 1001)
        click(h, 20)
        calibration(h)
        animation(h)
        files(h, root)
        assert not (root / "langue.txt").exists()


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("Assertions required")
    check(Path(sys.argv[1]))
