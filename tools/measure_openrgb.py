"""Benchmark the standalone OpenRGB server on Windows x64. Requires Python 3.11+ and psutil.

Save the official ZIP from URL as .local/openrgb04/portable.zip.
Run python tools/measure_openrgb.py from the repository root. No driver required.
Overwrites the measurement in proof/.
"""

import ctypes
import datetime
import hashlib
import json
import os
import socket
import statistics
import struct
import subprocess
import tempfile
import time
import zipfile
from pathlib import Path

import psutil

URL = "https://codeberg.org/OpenRGB/OpenRGB/releases/download/release_1.1/OpenRGB_1.1_Windows_64_8e16de2.zip"
SHA256 = "63291726c6fc84eb479ef2ee752e97e1187f6ce9c49fd27eee40ded588a8172a"
LOCAL = Path(".local/openrgb04").resolve()
HOST = "127.0.0.1"
CPUS = psutil.cpu_count()
HEADER = struct.Struct("<4sIII")
WARMUP = 10
SECONDS = 30


def request(stream, opcode, payload=b""):
    stream.write(HEADER.pack(b"ORGB", 0, opcode, len(payload)) + payload)
    stream.flush()
    return receive(stream, opcode)


def receive(stream, opcode):
    magic, index, packet, size = HEADER.unpack(stream.read(HEADER.size))
    if (magic, index, packet) != (b"ORGB", 0, opcode) or size > 256:
        raise RuntimeError(f"Unexpected SDK packet {packet}, expected {opcode}")
    data = stream.read(size)
    if len(data) != size:
        raise EOFError("Truncated response")
    return data


def ack(stream, opcode):
    if receive(stream, 10) != struct.pack("<II", opcode, 0):
        raise RuntimeError("Invalid SDK acknowledgment")


def visible(pid):
    windows = []

    @ctypes.WINFUNCTYPE(ctypes.c_bool, ctypes.c_void_p, ctypes.c_void_p)
    def inspect(hwnd, _):
        owner = ctypes.c_ulong()
        handle = ctypes.c_void_p(hwnd)
        ctypes.windll.user32.GetWindowThreadProcessId(handle, ctypes.byref(owner))
        if owner.value == pid and ctypes.windll.user32.IsWindowVisible(handle):
            windows.append(hwnd)
        return True

    ctypes.windll.user32.EnumWindows(inspect, 0)
    return bool(windows)


def cpu(proc):
    times = proc.cpu_times()
    return times.user + times.system


def measure(proc, stream=None):
    start = time.monotonic()
    before = cpu(proc)
    samples = []
    for second in range(1, SECONDS + 1):
        if stream:
            if request(stream, 0) != bytes(4):
                raise RuntimeError("Unexpected controller count")
            ack(stream, 0)
        time.sleep(max(0, start + second - time.monotonic()))
        if visible(proc.pid) or proc.children():
            raise RuntimeError("Unexpected window or child process")
        samples.append(proc.memory_info())
    delta = cpu(proc) - before
    elapsed = time.monotonic() - start
    result = {
        "elapsed_s": round(elapsed, 4),
        "cpu_s": round(delta, 6),
        "cpu_total_pct": round(100 * delta / elapsed / CPUS, 6),
        "controller_count_reads": SECONDS if stream else 0,
    }
    for field in ("rss", "private"):
        values = [getattr(sample, field) / 2**20 for sample in samples]
        result[field + "_mib_median"] = round(statistics.median(values), 3)
        result[field + "_mib_max"] = round(max(values), 3)
    print(result, flush=True)
    return result


def run(work, report):
    archive = LOCAL / "portable.zip"
    if hashlib.sha256(archive.read_bytes()).hexdigest() != SHA256:
        raise RuntimeError("Archive differs from the benchmark archive")
    with zipfile.ZipFile(archive) as package:
        package.extractall(work)
    exe = work / "OpenRGB Windows 64-bit/OpenRGB.exe"
    config = work / "OpenRGB"
    config.mkdir()
    with socket.socket() as probe:
        probe.bind((HOST, 0))
        address = probe.getsockname()
    args = [
        exe,
        "--nodetect",
        "--noautoconnect",
        "--config",
        config,
        "--server",
        "--server-host",
        HOST,
        "--server-port",
        str(address[1]),
    ]
    with (LOCAL / "server.log").open("wb") as log:
        child = subprocess.Popen(
            args,
            cwd=work,
            env={**os.environ, "APPDATA": str(work)},
            creationflags=subprocess.CREATE_NO_WINDOW,
            stdin=subprocess.DEVNULL,
            stdout=log,
            stderr=subprocess.STDOUT,
        )
        try:
            proc = psutil.Process(child.pid)
            for _ in range(100):
                if child.poll() is not None or visible(child.pid):
                    raise RuntimeError("Could not start in headless mode")
                listeners = [
                    c.laddr for c in proc.net_connections() if c.status == "LISTEN"
                ]
                if listeners:
                    if listeners != [address]:
                        raise RuntimeError("Unexpected listener")
                    break
                time.sleep(0.1)
            else:
                raise TimeoutError("Server unavailable")
            print("Isolated server ready", flush=True)
            time.sleep(WARMUP)
            report["idle"] = [measure(proc) for _ in range(3)]
            with (
                socket.create_connection(address, timeout=2) as client,
                client.makefile("rwb") as stream,
            ):
                if request(stream, 40, struct.pack("<I", 6)) != struct.pack("<I", 6):
                    raise RuntimeError("Unexpected SDK version")
                report["server"] = receive(stream, 51).rstrip(b"\0").decode()
                ack(stream, 40)
                if not report["server"].startswith("OpenRGB 1.1"):
                    raise RuntimeError("Unexpected OpenRGB version")
                time.sleep(WARMUP)
                report["read_1hz"] = [measure(proc, stream) for _ in range(3)]
        finally:
            if child.poll() is None:
                child.terminate()
            child.wait(timeout=10)
            if psutil.pid_exists(child.pid):
                raise RuntimeError("Could not confirm process exit")
            print("Server stopped", flush=True)
    with socket.socket() as probe:
        if probe.connect_ex(address) == 0:
            raise RuntimeError("Port still listening")
    report["process_and_listener_gone"] = True


if __name__ == "__main__":
    if os.name != "nt":
        raise SystemExit("Windows required")
    result = {
        "started_utc": datetime.datetime.now(datetime.UTC).isoformat(),
        "archive": URL,
        "sha256": SHA256,
        "sdk": 6,
        "logical_cpus": CPUS,
        "warmup_each_s": WARMUP,
        "memory_samples_hz": 1,
        "scope": "Server only, no UI or detection, 127.0.0.1, zero controllers. Client excluded.",
    }
    with tempfile.TemporaryDirectory(dir=LOCAL) as tmp:
        run(Path(tmp), result)
    Path("proof/openrgb-04.json").write_text(
        json.dumps(result, ensure_ascii=False, indent=2) + "\n", encoding="utf-8"
    )
