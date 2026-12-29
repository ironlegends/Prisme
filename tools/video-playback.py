"""Local Windows benchmark with a 1920 × 1080 display.

Example from the repository with the NASA video available locally and Prisme running

    python tools/video-playback.py aurore.webm Prisme resultats-prisme

Reference environment with Python 3.13, numpy 2.5.5, opencv-python-headless
5.1.0.95, psutil 7.2.2 and PowerShell 7 on PATH. Set up the effect and
window state manually. Full-screen playback may affect lighting already
synchronized with the display. Press Escape to stop playback. The option
--ecran 2 assumes exactly two displays with capture set to the second.

Each run writes N.json and N-samples.json. Raw columns contain time since
the first frame (s), cumulative process CPU time (s), resident and private
memory (MiB), then cumulative page faults if available.
"""

import argparse
import ctypes as ct
import hashlib
import json
import os
import shutil
import struct
import subprocess
import sys
import time
from contextlib import contextmanager
from ctypes import wintypes as wt
from pathlib import Path
from statistics import median

import cv2
import numpy as np
import psutil

VIDEO_SHA256 = "4a3db1b65f8959ad3598075506ff8853afad8724493447c18d406da514320a65"
WIDTH, HEIGHT, FPS, FRAMES = 1920, 1080, 25, 1239
TARGETS = ("Prisme", "SignalRgb")
GPU_SCRIPT = Path(__file__).resolve().with_name("video-gpu.ps1")


def digest(path):
    with Path(path).open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def active_process(name):
    targets = {target.lower() + ".exe" for target in TARGETS}
    matches = [p for p in psutil.process_iter(["name"])
               if (p.info["name"] or "").lower() in targets]
    if len(matches) != 1 or matches[0].info["name"].lower() != name.lower() + ".exe":
        raise RuntimeError(f"Only a single instance of {name} may be running.")
    return matches[0]


def origin(monitors, screen):
    main = [m for m in monitors if m[:2] == (0, 0)]
    if len(main) != 1 or screen not in (1, 2):
        raise RuntimeError("Could not identify the playback display.")
    if screen == 2 and len(monitors) != 2:
        raise RuntimeError("Secondary display measurement requires exactly two displays.")
    x, y, right, bottom = next(m for m in monitors if (m == main[0]) == (screen == 1))
    if (right - x, bottom - y) != (WIDTH, HEIGHT):
        raise RuntimeError("Playback display must be set to 1920 × 1080.")
    return x, y


@contextmanager
def display(screen=1):
    user, gdi, kernel = ct.windll.user32, ct.windll.gdi32, ct.windll.kernel32
    ptr, integer, uint = ct.c_void_p, ct.c_int, ct.c_uint

    def bind(function, result, *args):
        function.restype, function.argtypes = result, args

    bind(user.SetProcessDpiAwarenessContext, integer, ptr)
    bind(kernel.GetModuleHandleW, ptr, wt.LPCWSTR)
    bind(kernel.SetThreadExecutionState, uint, uint)
    bind(user.CreateWindowExW, ptr, uint, wt.LPCWSTR, wt.LPCWSTR, uint,
         integer, integer, integer, integer, ptr, ptr, ptr, ptr)
    bind(user.ShowWindow, integer, ptr, integer)
    bind(user.UpdateWindow, integer, ptr)
    bind(user.GetDC, ptr, ptr)
    bind(user.ReleaseDC, integer, ptr, ptr)
    bind(user.DestroyWindow, integer, ptr)
    bind(user.IsWindow, integer, ptr)
    bind(user.PeekMessageW, integer, ptr, ptr, uint, uint, uint)
    bind(user.TranslateMessage, integer, ptr)
    bind(user.DispatchMessageW, ct.c_ssize_t, ptr)
    bind(gdi.SetDIBitsToDevice, integer, ptr, integer, integer, uint, uint,
         integer, integer, uint, uint, ptr, ptr, uint)
    user.SetProcessDpiAwarenessContext(-4)
    callback = ct.WINFUNCTYPE(integer, ptr, ptr, ct.POINTER(wt.RECT), ct.c_ssize_t)
    monitors = []

    @callback
    def add_monitor(handle, dc, area, data):
        r = area.contents
        monitors.append((r.left, r.top, r.right, r.bottom))
        return 1

    bind(user.EnumDisplayMonitors, integer, ptr, ptr, callback, ct.c_ssize_t)
    if not user.EnumDisplayMonitors(None, None, add_monitor, 0):
        raise RuntimeError("Cannot enumerate displays.")
    x, y = origin(monitors, screen)
    window = dc = None
    if not kernel.SetThreadExecutionState(0x80000003):
        raise RuntimeError("Cannot keep the display awake.")
    try:
        # Topmost window without activation or a taskbar entry.
        window = user.CreateWindowExW(
            0x08000000 | 0x80 | 8, "STATIC", "Prisme · lecture locale", 0x80000000,
            x, y, WIDTH, HEIGHT, None, None, kernel.GetModuleHandleW(None), None)
        if not window:
            raise RuntimeError("Cannot create playback window.")
        user.ShowWindow(window, 4)
        user.UpdateWindow(window)
        dc = user.GetDC(window)
        if not dc:
            raise RuntimeError("GDI context unavailable.")
        message = ct.create_string_buffer(96)
        info = ct.create_string_buffer(struct.pack(
            "<IiiHHIIiiII", 40, WIDTH, -HEIGHT, 1, 24, 0, WIDTH * HEIGHT * 3, 0, 0, 0, 0))

        def paint(frame):
            if user.GetAsyncKeyState(27) & 0x8000:
                raise RuntimeError("Playback interrupted by Escape.")
            if (frame.shape != (HEIGHT, WIDTH, 3) or frame.dtype != np.uint8
                    or not frame.flags.c_contiguous):
                raise RuntimeError("Expected a 1920 × 1080 24-bit BGR frame.")
            while user.PeekMessageW(message, window, 0, 0, 1):
                user.TranslateMessage(message)
                user.DispatchMessageW(message)
            if not user.IsWindow(window):
                raise RuntimeError("Playback window closed.")
            if not gdi.SetDIBitsToDevice(dc, 0, 0, WIDTH, HEIGHT, 0, 0, 0, HEIGHT,
                                       frame.ctypes.data, info, 0):
                raise RuntimeError("GDI display failed.")
            gdi.GdiFlush()

        yield paint
    finally:
        if dc:
            user.ReleaseDC(window, dc)
        if window:
            user.DestroyWindow(window)
        kernel.SetThreadExecutionState(0x80000000)


def playback(path, paint, process, samples):
    capture = cv2.VideoCapture(str(path))
    late = []
    try:
        for index in range(FRAMES):
            ok, frame = capture.read()
            if not ok:
                raise RuntimeError(f"Cannot decode frame {index + 1}.")
            if index == 0:
                start = time.perf_counter()
            target = start + index / FPS
            time.sleep(max(target - time.perf_counter(), 0))
            paint(frame)
            late.append((time.perf_counter() - target) * 1000)
            if index % 6 == 1:
                if not process.is_running():
                    raise RuntimeError("Measured process exited early.")
                with process.oneshot():
                    cpu = process.cpu_times()
                    mem = process.memory_info()
                    samples.append([time.perf_counter() - start, cpu.user + cpu.system,
                                    mem.rss / 1048576, mem.private / 1048576,
                                    getattr(mem, "num_page_faults", None)])
        return {
            "frames": FRAMES,
            "elapsed": round(time.perf_counter() - start, 3),
            "lateOver40": sum(v > 40 for v in late),
            "p95Ms": round(float(np.percentile(late, 95)), 2),
        }
    finally:
        capture.release()


def summary(name, executable_hash, run, samples, play, gpu):
    delta = samples[-1][0] - samples[0][0]
    processors = os.cpu_count()
    return {
        "process": name,
        "sha256": executable_hash,
        "video_sha256": VIDEO_SHA256,
        "series": run,
        "processors": processors,
        "samples": len(samples),
        "elapsed": round(delta, 3),
        "cpuPct": round((samples[-1][1] - samples[0][1]) / delta / processors * 100, 4),
        "residentMiB": round(median(s[2] for s in samples), 2),
        "privateMiB": round(median(s[3] for s in samples), 2),
        "maxResident": round(max(s[2] for s in samples), 2),
        "playback": play,
        "gpu": gpu,
    }


def measure(args):
    if digest(args.video) != VIDEO_SHA256:
        raise RuntimeError(f"Incorrect NASA video. Expected SHA-256 {VIDEO_SHA256}.")
    pwsh = shutil.which("pwsh.exe")
    if not pwsh or not GPU_SCRIPT.is_file():
        raise RuntimeError("PowerShell 7 and tools/video-gpu.ps1 are required.")
    process = active_process(args.processus)
    executable_hash = digest(process.exe())
    args.sortie.mkdir(parents=True, exist_ok=False)
    cv2.setNumThreads(2)
    with display(args.ecran) as paint:
        marker = np.full((HEIGHT, WIDTH, 3), (112, 60, 18), dtype=np.uint8)
        start = time.perf_counter()
        while time.perf_counter() - start < 1:
            paint(marker)
            time.sleep(0.04)
        for run in range(1, args.series + 1):
            samples = []
            command = [pwsh, "-NonInteractive", "-NoProfile", "-File", str(GPU_SCRIPT),
                       "-ProcessId", str(process.pid), "-Seconds", "46"]
            with subprocess.Popen(command, cwd=GPU_SCRIPT.parent, stdin=subprocess.DEVNULL,
                                  stdout=subprocess.PIPE, stderr=subprocess.PIPE,
                                  creationflags=subprocess.CREATE_NO_WINDOW) as gpu:
                try:
                    play = playback(args.video, paint, process, samples)
                    logs, errors = gpu.communicate(timeout=6)
                finally:
                    if gpu.poll() is None:
                        gpu.kill()
                        gpu.communicate()
            if gpu.returncode:
                print("GPU reading unavailable.", errors.decode(errors="replace")[:230],
                      file=sys.stderr)
            result = summary(args.processus, executable_hash, run, samples, play,
                             json.loads(logs) if not gpu.returncode else None)
            result["screen"] = args.ecran
            with (args.sortie / f"{run}-samples.json").open("x", encoding="utf-8") as stream:
                json.dump(samples, stream)
            with (args.sortie / f"{run}.json").open("x", encoding="utf-8") as stream:
                json.dump(result, stream, indent=2)
            print(json.dumps(result), flush=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__, add_help=False,
                                     formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("-h", "--help", "--aide", action="help", help="show this help")
    parser.add_argument("video", type=Path, help="local reference WebM file")
    parser.add_argument("processus", choices=TARGETS, help="running process")
    parser.add_argument("sortie", type=Path, help="new results directory")
    parser.add_argument("--series", type=int, default=3, help="number of runs (default 3)")
    parser.add_argument("--ecran", type=int, choices=(1, 2), default=1, help="playback display (default 1)")
    args = parser.parse_args()
    if args.series < 1:
        parser.error("At least one run is required.")
    if sys.platform != "win32":
        parser.error("This benchmark requires Windows.")
    try:
        measure(args)
    except (OSError, RuntimeError, psutil.Error, subprocess.SubprocessError, cv2.error) as error:
        parser.exit(1, f"Mesure interrompue. {error}\n")


if __name__ == "__main__":
    main()
