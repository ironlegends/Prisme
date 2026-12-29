"""Run a window test on a separate, invisible Windows desktop, without the mouse.

Usage: python -X utf8 tools/tests/windows/hidden_desktop.py <command> [arguments...]
The screen, the keyboard and the mouse stay free during the test.
Nothing outlives it: after five minutes, or if this launcher stops, the test and its windows stop.
A fake notification area answers Prisme's icon there, because this desktop has no Explorer.
Windows hides the mouse position there: `test_tray` needs the real desktop to open its menu.
"""

import ctypes as ct
import os
import subprocess
import sys
import threading
from ctypes import wintypes as wt

U = ct.WinDLL("user32", use_last_error=True)
K = ct.WinDLL("kernel32", use_last_error=True)
PROC = ct.WINFUNCTYPE(ct.c_ssize_t, wt.HWND, wt.UINT, wt.WPARAM, wt.LPARAM)
GENERIC_ALL = 0x10000000
WM_COPYDATA = 0x4A


class WindowClass(ct.Structure):
    _fields_ = [("style", wt.UINT), ("proc", PROC), ("extra", ct.c_int), ("extra_h", ct.c_int),
                ("inst", wt.HINSTANCE), ("icon", wt.HICON), ("cursor", wt.HANDLE),
                ("brush", wt.HBRUSH), ("menu", wt.LPCWSTR), ("name", wt.LPCWSTR)]


class StartupInfo(ct.Structure):
    _fields_ = [("cb", wt.DWORD), ("reserved", wt.LPWSTR), ("desktop", wt.LPWSTR),
                ("title", wt.LPWSTR), ("place", wt.DWORD * 7), ("flags", wt.DWORD),
                ("show", wt.WORD), ("size", wt.WORD), ("data", ct.c_void_p),
                ("stdin", wt.HANDLE), ("stdout", wt.HANDLE), ("stderr", wt.HANDLE)]


class ProcessInfo(ct.Structure):
    _fields_ = [("process", wt.HANDLE), ("thread", wt.HANDLE), ("pid", wt.DWORD), ("tid", wt.DWORD)]


def declare(lib, name, result, *args):
    f = getattr(lib, name)
    f.restype, f.argtypes = result, args
    return f


create_desktop = declare(U, "CreateDesktopW", wt.HANDLE, wt.LPCWSTR, ct.c_void_p, ct.c_void_p,
                         wt.DWORD, wt.DWORD, ct.c_void_p)
close_desktop = declare(U, "CloseDesktop", wt.BOOL, wt.HANDLE)
set_desktop = declare(U, "SetThreadDesktop", wt.BOOL, wt.HANDLE)
default = declare(U, "DefWindowProcW", ct.c_ssize_t, wt.HWND, wt.UINT, wt.WPARAM, wt.LPARAM)
create = declare(U, "CreateWindowExW", wt.HWND, wt.DWORD, wt.LPCWSTR, wt.LPCWSTR, wt.DWORD,
                 ct.c_int, ct.c_int, ct.c_int, ct.c_int, wt.HWND, wt.HMENU, wt.HINSTANCE, ct.c_void_p)
start = declare(K, "CreateProcessW", wt.BOOL, wt.LPCWSTR, wt.LPWSTR, ct.c_void_p, ct.c_void_p,
                wt.BOOL, wt.DWORD, ct.c_void_p, wt.LPCWSTR, ct.POINTER(StartupInfo), ct.POINTER(ProcessInfo))
wait = declare(K, "WaitForSingleObject", wt.DWORD, wt.HANDLE, wt.DWORD)
exit_code = declare(K, "GetExitCodeProcess", wt.BOOL, wt.HANDLE, ct.POINTER(wt.DWORD))
std = declare(K, "GetStdHandle", wt.HANDLE, wt.DWORD)
inherit = declare(K, "SetHandleInformation", wt.BOOL, wt.HANDLE, wt.DWORD, wt.DWORD)
create_job = declare(K, "CreateJobObjectW", wt.HANDLE, ct.c_void_p, wt.LPCWSTR)
set_job = declare(K, "SetInformationJobObject", wt.BOOL, wt.HANDLE, ct.c_int, ct.c_void_p, wt.DWORD)
join_job = declare(K, "AssignProcessToJobObject", wt.BOOL, wt.HANDLE, wt.HANDLE)
resume = declare(K, "ResumeThread", wt.DWORD, wt.HANDLE)


def tray(desktop, ready):
    """Answer "yes" to Shell_NotifyIcon, like the real taskbar."""
    @PROC
    def answer(h, msg, w, l):
        return 1 if msg == WM_COPYDATA else default(h, msg, w, l)
    if not set_desktop(desktop):
        raise ct.WinError(ct.get_last_error())
    cls = WindowClass(proc=answer, name="Shell_TrayWnd")
    U.RegisterClassW(ct.byref(cls))
    create(0, cls.name, "", 0, 0, 0, 0, 0, None, None, None, None)
    ready.set()
    msg = wt.MSG()
    while U.GetMessageW(ct.byref(msg), None, 0, 0) > 0:
        U.DispatchMessageW(ct.byref(msg))


def run(command):
    name = f"PrismeTests-{os.getpid()}"
    desktop = create_desktop(name, None, None, 0, GENERIC_ALL, None)
    if not desktop:
        raise ct.WinError(ct.get_last_error())
    ready = threading.Event()
    threading.Thread(target=tray, args=(desktop, ready), daemon=True).start()
    if not ready.wait(5):
        raise TimeoutError("The test desktop is unavailable")
    handles = [std(n & 0xFFFFFFFF) for n in (-10, -11, -12)]
    for h in handles:
        inherit(h, 1, 1)
    info = StartupInfo(desktop=f"WinSta0\\{name}", flags=0x100,
                       stdin=handles[0], stdout=handles[1], stderr=handles[2])
    info.cb = ct.sizeof(info)
    # Closing this Windows job stops all it holds, even if this launcher is killed.
    job = create_job(None, None)
    limits = (ct.c_ubyte * 144)()  # JOBOBJECT_EXTENDED_LIMIT_INFORMATION
    wt.DWORD.from_buffer(limits, 16).value = 0x2000  # JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE
    if not set_job(job, 9, limits, len(limits)):
        raise ct.WinError(ct.get_last_error())
    child = ProcessInfo()
    line = ct.create_unicode_buffer(subprocess.list2cmdline(command))
    # No console, and suspended until it has joined the job.
    if not start(None, line, None, None, True, 0x08000004, None, None, ct.byref(info), ct.byref(child)):
        raise ct.WinError(ct.get_last_error())
    if not join_job(job, child.process):
        raise ct.WinError(ct.get_last_error())
    resume(child.thread)
    if wait(child.process, 300_000):
        print("Test stopped after five minutes", flush=True)
        return 1
    code = wt.DWORD()
    exit_code(child.process, ct.byref(code))
    close_desktop(desktop)
    return code.value


if __name__ == "__main__":
    sys.exit(run(sys.argv[1:]))
