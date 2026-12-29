"""Exercise Windows editing gestures in the studio. The lab never controls hardware."""

from __future__ import annotations

import ctypes as ct
import json
import os
import subprocess
import sys
import tempfile
import time
from contextlib import contextmanager, nullcontext
from ctypes import wintypes as wt
from pathlib import Path

from test_studio import exists, post, process
from test_ui import PTR, RECT, child, define, find, send, u, visible, wait_for

CLASS = "PrismeLabIsolated"
style = define(u, "GetWindowLongW", ct.c_long, PTR, ct.c_int)
set_pos = define(u, "SetWindowPos", ct.c_int, PTR, PTR, *([ct.c_int] * 4), ct.c_uint)
point_to_screen = define(u, "ClientToScreen", ct.c_int, PTR, ct.POINTER(wt.POINT))
child_at = define(u, "ChildWindowFromPointEx", PTR, PTR, wt.POINT, ct.c_uint)
top_popup = define(u, "GetLastActivePopup", PTR, PTR)
enabled = define(u, "IsWindowEnabled", ct.c_int, PTR)
rect_of = define(u, "GetWindowRect", ct.c_int, PTR, ct.POINTER(RECT))
geometry = define(u, "GetClientRect", ct.c_int, PTR, ct.POINTER(RECT))
children = define(u, "GetDlgCtrlID", ct.c_int, PTR)
get_dpi = define(u, "GetDpiForWindow", ct.c_uint, PTR)


def title(h):
    buf = ct.create_unicode_buffer(1024)
    send(h, 13, len(buf), ct.addressof(buf))
    return buf.value


def rect(h):
    r = RECT()
    assert geometry(h, ct.byref(r))
    return r.right, r.bottom


def box(h):
    r = RECT()
    assert rect_of(h, ct.byref(r))
    return r.left, r.top, r.right, r.bottom


def button(h, n):
    try:
        c = wait_for(lambda: c if (c := child(h, n)) and visible(c) else None)
    except TimeoutError as e:
        raise AssertionError((n, title(h))) from e
    assert c and visible(c) and process(c) == process(h), (n, title(h))
    return c


def pos(x, y):
    return (round(x) & 65535) | ((round(y) & 65535) << 16)


def hit(h, n, fraction=0.5, vertical=0.5):
    c = button(h, n)
    x, y, _, _ = box(c)
    w, b = rect(c)
    px, py = round(w * fraction), round(b * vertical)
    # Check this window's stack even if another application is in the foreground.
    origin = wt.POINT(0, 0)
    assert point_to_screen(h, ct.byref(origin))
    actual = child_at(h, wt.POINT(x + px - origin.x, y + py - origin.y), 1)
    assert actual == c, (n, title(c), x, y, actual, children(actual or 0))
    return c, pos(px, py)


def click(h, n, fraction=0.5, vertical=0.5):
    assert process(h) == process(find(CLASS, None)), "Isolated process required"
    assert h != find(CLASS, None) or n not in (17, 98, 100, 103, 165), (
        "External action rejected"
    )
    c, p = hit(h, n, fraction, vertical)
    assert enabled(c), (n, title(c))
    send(c, 0x201, 1, p)
    post(c, 0x202, 0, p)
    time.sleep(0.09)


def write(h, n, text):
    c = button(h, n)
    buf = ct.create_unicode_buffer(text)
    assert send(c, 12, 0, ct.addressof(buf))
    time.sleep(0.08)


def slide(h, n, a, b):
    c, p = hit(h, n, a, 0.58)
    _, q = hit(h, n, b, 0.58)
    send(c, 0x201, 1, p)
    send(c, 0x200, 1, q)
    send(c, 0x202, 0, q)
    time.sleep(0.08)


def drag(h, a, b):
    send(h, 0x201, 1, pos(*a))
    for i in range(1, 10):
        send(h, 0x200, 1, pos(*(x + (y - x) * i / 9 for x, y in zip(a, b))))
    send(h, 0x202, 0, pos(*b))
    time.sleep(0.1)


def key(h, vk):
    assert process(h) == process(find(CLASS, None))
    assert post(h, 0x100, vk, 1)
    # Enter or Escape can destroy the picker between messages.
    if not post(h, 0x101, vk, 0xC0000001):
        assert vk in (13, 27) and not exists(h)
    time.sleep(0.08)


def popup(h, n):
    click(h, n)
    dlg = wait_for(lambda: find("PrismeStudioPicker", None))
    assert process(dlg) == process(h)
    wait_for(lambda: visible(dlg) and child(dlg, 2))
    return dlg


def choose(h, n, index=None, query=None):
    dlg = popup(h, n)
    if query is not None:
        write(dlg, 101, query)
        button(dlg, 10)
    if index is None:
        key(button(dlg, 101), 13)
    else:
        c = button(dlg, 10 + index)
        assert post(c, 0xF5, 0, 0)
    wait_for(lambda: not exists(dlg))
    time.sleep(0.1)


def tool(h, name):
    dlg = popup(h, 923)
    labels = {title(c): i for i in range(10, 20) if (c := child(dlg, i)) and visible(c)}
    assert name in labels, (name, labels)
    click(dlg, labels[name])
    wait_for(lambda: not exists(dlg))


def number(h, n, value, finish=13):
    click(h, n, 0.96)
    write(h, 208, str(value))
    key(button(h, 208), finish)
    wait_for(lambda: not visible(child(h, 208)))


def resize(h, w, b):
    x, y, r, t = box(h)
    cw, ch = rect(h)
    assert set_pos(h, None, 20, 12, w + r - x - cw, b + t - y - ch, 0x0040)
    time.sleep(0.15)
    assert rect(h) == (w, b), (w, b, rect(h))


def mock_strip(root):
    """Install a synthetic ten-segment layout under the test process's private app data."""
    folder = root / "GoveeDesktop" / "config"
    folder.mkdir(parents=True, exist_ok=True)
    descriptor = dict(SkuId="H61D3", SegmentNums=10, IsSupportedLAN=True,
                      IsLanOn=True, DeviceId="studio-lab-fixture")
    regions = [dict(areaIndex=i, startColIndex=i, startRowIndex=0,
                    colSpanCount=1, rowSpanCount=1) for i in range(10)]
    segments = [dict(segmentIndex=i+1, areaIndex=i) for i in range(10)]
    light = dict(sku=descriptor["SkuId"], device=descriptor["DeviceId"], segments=segments)
    group = dict(on=1, devices=[light], templates=[dict(areaSettings=regions)])
    (folder / "device_info.ini").write_text(
        f"Device={json.dumps([descriptor])}\nDreamviewList={json.dumps([group])}\n",
        encoding="utf-8",
    )


@contextmanager
def isolated(exe, parent=None, *, language="fr", strip=False):
    """Keep legacy French assertions explicit. Use language=None for a clean first run."""
    assert not find(CLASS, None), "A Prisme lab is already running."
    assert CLASS.encode("utf-16-le") in exe.read_bytes(), (
        "Build with --features studio-lab"
    )
    assert exe.resolve().name.lower() in (
        "lab-base.exe",
        "prisme.exe",
        "prisme-lab.exe",
    )
    with (
        tempfile.TemporaryDirectory(prefix="PrismeStudio-")
        if parent is None
        else nullcontext(parent)
    ) as td:
        root = Path(td)
        (root / "Prisme").mkdir(exist_ok=True)
        if strip:
            mock_strip(root)
        pref = root / "Prisme" / "langue.txt"
        if language is not None and not pref.exists():
            pref.write_text(language, encoding="utf-8")
        env = dict(os.environ, LOCALAPPDATA=str(td), PRISME_WIN32_TEST="1")
        app = subprocess.Popen(
            [str(exe.resolve())], env=env, creationflags=subprocess.CREATE_NO_WINDOW
        )
        h = None
        try:
            h = wait_for(lambda: find(CLASS, None))
            assert process(h) == app.pid
            wait_for(lambda: visible(h) and child(h, 18))
            time.sleep(0.55)
            yield h, root / "Prisme"
        finally:
            if h and process(h) == app.pid and app.poll() is None:
                modal = top_popup(h)
                if modal and modal != h and process(modal) == app.pid:
                    post(modal, 16, 0, 0)
                    time.sleep(0.1)
                post(h, 16, 0, 0)
            try:
                app.wait(timeout=10)
            except subprocess.TimeoutExpired:
                app.kill()
                app.wait()
                raise
            assert app.returncode == 0 and not exists(h), app.returncode


def editing(h, root):
    dlg = popup(h, 405)
    w, b = rect(dlg)
    drag(dlg, (w - 8, 102), (w - 8, b - 42))
    assert title(button(dlg, 10)) != "Ambiance écran"
    write(dlg, 101, "zzz___")
    assert not visible(child(dlg, 10))
    key(button(dlg, 101), 13)
    assert exists(dlg)
    write(dlg, 101, "aurore boreale")
    assert "Aurore" in title(button(dlg, 10))
    key(button(dlg, 101), 13)
    wait_for(lambda: not exists(dlg))
    wait_for(lambda: "Aurore" in title(button(h, 405)))
    old = title(button(h, 56))
    dlg = popup(h, 56)
    write(dlg, 101, "bleu")
    assert not enabled(button(dlg, 1))
    key(button(dlg, 101), 13)
    assert exists(dlg)
    write(dlg, 101, "255,73,116")
    assert enabled(button(dlg, 1))
    key(button(dlg, 101), 27)
    wait_for(lambda: not exists(dlg))
    assert old == title(button(h, 56))
    dlg = popup(h, 56)
    drag(dlg, (45, 60), (310, 136))
    assert title(button(dlg, 101)).startswith("#")
    write(dlg, 101, "#eb1357")
    click(dlg, 1)
    wait_for(lambda: not exists(dlg))
    assert "#EB1357" in title(button(h, 56))
    click(h, 401)
    assert old == title(button(h, 56))
    choose(h, 408, 1)
    assert "Verticale" in title(button(h, 408))
    choose(h, 405, query="ville nocturne")
    assert "Ville nocturne" in title(button(h, 405))
    print("Search, scrollbar, colors, Cancel and Enter OK", flush=True)
    value = title(button(h, 400))
    number(h, 400, 123)
    assert title(button(h, 400)) == value
    number(h, 400, 7, 27)
    assert title(button(h, 400)) == value
    number(h, 400, 58)
    assert "58 %" in title(button(h, 400))
    key(button(h, 400), 39)
    assert "59 %" in title(button(h, 400))
    click(h, 21)
    click(h, 1001, 0.94, 0.87)
    favorites = root / "favoris.json"
    assert json.loads(
        wait_for(lambda: favorites.read_text() if favorites.exists() else None)
    ) == [1]
    click(h, 431)
    assert not visible(child(h, 1000)) and visible(child(h, 1001))
    click(h, 1001, 0.94, 0.87)
    button(h, 435)
    click(h, 435)
    choose(h, 436, 2)
    assert not visible(child(h, 1000)) and visible(child(h, 1017))
    click(h, 430)
    assert visible(child(h, 1000))
    click(h, 20)
    print(
        "Invalid values, Escape, precise values, arrow keys, favorites and collections OK",
        flush=True,
    )


def check(exe):
    with isolated(exe) as (h, root):
        assert style(h, -16) & 0x50000 == 0x50000, "Window is not resizable"
        for w, b in ((1440, 900), (1232, 782), (1000, 708)):
            resize(h, w, b)
            for i in (21, 20, 22, 920, 23, 24, 25, 26, 29, 176):
                click(h, i)
            for name, control in (
                ("Rendu", 300),
                ("Calques", 480),
                ("Peinture LED", 453),
                ("Mouvement", 801),
                ("Audio", 904),
            ):
                tool(h, name)
                hit(h, control)
            click(h, 20)
            hit(h, 18)
            hit(h, 17)
        print("Three sizes, navigation and persistent controls OK", flush=True)
        editing(h, root)
        number(h, 400, 100)
        # The right side of the compact slider opens numeric input.
        slide(h, 400, 0.1, 0.30)
        changed = title(button(h, 400))
        assert "100" not in changed
        click(h, 401)
        assert "100" in title(button(h, 400))
        click(h, 402)
        assert title(button(h, 400)) == changed
        click(h, 21)
        write(h, 207, "aurore")
        click(h, 1001)
        click(h, 20)
        assert "Aurore" in title(button(h, 405))
        print("Slider, history and filter OK", flush=True)
        click(h, 29)
        write(h, 206, "Lumière")
        click(h, 153)
        wait_for((root / "collections.json").is_file)
        profile = json.loads((root / "collections.json").read_text(encoding="utf-8"))
        assert profile["slots"][0]["look"]["scene"] == "Aurora"
        assert 0 < profile["slots"][0]["look"]["level"] < 100
        print("Profile saved and values verified", flush=True)
    print("Clean lab shutdown", flush=True)


if __name__ == "__main__":
    check(Path(sys.argv[1]))
