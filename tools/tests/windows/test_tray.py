"""Exercise the studio-lab tray menu without global events."""

import ctypes as ct
import sys
import time
from pathlib import Path

from studio_windows import button, choose, click, isolated, key, title
from test_studio import owner, post, process
from test_ui import PTR, define, send, show, u, visible, wait_for

count = define(u, "GetMenuItemCount", ct.c_int, PTR)
caption = define(
    u, "GetMenuStringW", ct.c_int, PTR, ct.c_uint, ct.c_wchar_p, ct.c_int, ct.c_uint
)
flags = define(u, "GetMenuState", ct.c_uint, PTR, ct.c_uint, ct.c_uint)
BY_POSITION = 0x400


def choose_tray(h, name):
    # FindWindowW can return a hidden menu or another application's menu.
    # Only visible menus on the isolated studio's thread count.
    thread = owner(h, None)
    assert thread
    menu_class = define(u, "GetClassNameW", ct.c_int, PTR, ct.c_wchar_p, ct.c_int)
    callback = ct.WINFUNCTYPE(ct.c_int, PTR, ct.c_ssize_t)
    enumerate_thread = define(
        u, "EnumThreadWindows", ct.c_int, ct.c_uint, callback, ct.c_ssize_t
    )

    def own_popup():
        result = []

        @callback
        def inspect(win, _):
            if visible(win) and process(win) == process(h):
                buf = ct.create_unicode_buffer(64)
                if menu_class(win, buf, len(buf)) and buf.value == "#32768":
                    result.append(win)
            return 1

        enumerate_thread(thread, inspect, 0)
        return result[0] if len(result) == 1 else None

    assert not visible(h) and post(h, 0x8004, 1, 0x205)
    try:
        popup = wait_for(own_popup)
        menu = send(popup, 0x01E1, 0, 0)
        assert menu and 0 < count(menu) < 32
        labels = []
        positions = []
        for index in range(count(menu)):
            if flags(menu, index, BY_POSITION) & (0x800 | 3):
                continue
            buf = ct.create_unicode_buffer(200)
            caption(menu, index, buf, len(buf), BY_POSITION)
            labels.append(buf.value)
            positions.append(index)
        assert not any("Synchroniser" in v for v in labels), labels
        assert name in labels, labels
        target = positions[labels.index(name)]
        # A right-click menu may have no highlighted item.
        # Native navigation also visits disabled headings.
        for _ in range(count(menu) + 1):
            if flags(menu, target, BY_POSITION) & 0x80:
                break
            key(h, 0x28)
        assert own_popup() == popup and flags(menu, target, BY_POSITION) & 0x80
        key(h, 0x0D)
        wait_for(lambda: not own_popup())
        time.sleep(0.3)
    finally:
        if own_popup():
            post(h, 0x1F, 0, 0)  # WM_CANCELMODE


def test(exe):
    with isolated(exe) as (h, _):
        choose(h, 405, query="Aurore boréale")
        click(h, 420)
        show(h, 6)
        wait_for(lambda: not visible(h))
        # Minimizing brings another window to the foreground. Sending
        # a command during this transition cancels the Windows menu.
        foreground = define(u, "GetForegroundWindow", PTR)
        wait_for(lambda: (active := foreground()) and active != h)
        send(h, 0, 0, 0)
        ct.windll.dwmapi.DwmFlush()
        choose_tray(h, "50 %")
        choose_tray(h, "Mettre en pause")
        choose_tray(h, "Reprendre en aperçu local")
        choose_tray(h, "Ambiance écran")
        choose_tray(h, "Aurore boréale")
        choose_tray(h, "Ouvrir Prisme")
        wait_for(lambda: visible(h))
        assert "50 %" in title(button(h, 400))
        assert "Aurore" in title(button(h, 405))
        assert "Synchroniser" in title(button(h, 17))
        assert "Pause" in title(button(h, 16))
        print("OK · brightness, pause, resume in preview, screen, favorite and restore")


if __name__ == "__main__":
    test(Path(sys.argv[1]))
