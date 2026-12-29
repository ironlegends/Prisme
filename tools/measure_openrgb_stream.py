"""Windows x64 benchmark with OpenRGB 1.1 relaying three simulated SDK 6 controllers.

Run python -B tools/measure_openrgb_stream.py from the repository root with the
prerequisites for measure_openrgb.py. No hardware access. Both ports are ephemeral.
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
import sys
import tempfile
import time
import zipfile
from concurrent.futures import ThreadPoolExecutor
from contextlib import contextmanager
from pathlib import Path
from threading import Event

import psutil
from measure_openrgb import (
    CPUS,
    HEADER,
    HOST,
    LOCAL,
    SECONDS,
    SHA256,
    URL,
    WARMUP,
    cpu,
    visible,
)
sys.path.insert(0, str(Path(__file__).resolve().parent / "tests/windows"))
from test_openrgb import VERSION, packet, string

ROOT = Path(".local/flux04").resolve()
PIXELS = {42: 2, 73: 10, 11: 10}


def descriptor(index, remote=False):
    # Unlike the read probe, the relay needs a real zone to size
    # its color buffer (RGBController::SetupColors).
    n = PIXELS[index]
    if index == 42:
        model = "EVGA GeForce RTX 3080 FTW3 Ultra LHR"
        location = ""
        labels = ["Back Logo", "Front Logo"]
    else:
        model = "Corsair Vengeance RGB Pro DDR4"
        location = "SMBus, address " + ("0x59" if index == 73 else "0x5B")
        labels = ["LED"] * n
    body = struct.pack("<I", 2 if index == 42 else 1)
    body += b"".join(string(s) for s in (model, "Banc SDK", "", "", "", location))
    body += struct.pack("<HI", 1, 0) + string("Direct")
    body += bytes(40) + struct.pack("<IHH", 1, 0, 1)
    body += (
        string("Linear")
        + struct.pack("<IIIIHHIIH", 1, n, n, n, 0, 0, 0, 0, 0)
        + string("")
    )
    count = struct.pack("<H", n)
    body += count + b"".join(map(string, labels)) + count + bytes(4 * n)
    body += (
        struct.pack("<HI", 0, 2 if remote else 0)
        + string("")
        + struct.pack("<I", 1)
        + b"\0"
    )
    return struct.pack("<I", len(body) + 4) + body


def receive(stream):
    header = stream.read(HEADER.size)
    if not header:
        raise EOFError("SDK connection closed")
    magic, index, command, size = HEADER.unpack(header)
    if magic != b"ORGB" or size > 65536:
        raise ValueError("Invalid SDK header")
    body = stream.read(size)
    if len(body) != size:
        raise EOFError("Truncated SDK packet")
    return index, command, body


class Bench:
    def __init__(self, proc, address, fixture):
        self.proc = proc
        self.address = address
        self.fixture = fixture
        self.frames = []
        self.modes = []
        self.ready = Event()
        self.stopping = Event()

    def verify(self, client=None):
        expected = {
            (self.address, (), "LISTEN"),
            (self.peer, self.fixture, "ESTABLISHED"),
        }
        if client:
            expected.add((self.address, client.getsockname(), "ESTABLISHED"))
        actual = {
            (c.laddr, c.raddr, c.status)
            for c in self.proc.net_connections()
            if c.status != "TIME_WAIT"
        }
        if actual != expected or visible(self.proc.pid) or self.proc.children():
            raise RuntimeError(f"Server not isolated or unexpected connection {actual}")

    def serve(self, listener):
        conn, self.peer = listener.accept()
        with conn, conn.makefile("rb") as stream:
            # Stopping the process unblocks the read even when idle.
            if not any(
                c.laddr == self.peer and c.raddr == self.fixture
                for c in self.proc.net_connections()
            ):
                raise RuntimeError("Unidentified simulator client")
            try:
                while True:
                    index, command, body = receive(stream)
                    out = b""
                    if command == 40 and body == VERSION:
                        out = packet(0, 40, VERSION) + packet(0, 51, b"Fixture\0")
                    elif command == 52:
                        out = packet(0, 53, struct.pack("<I", 1))
                    elif command == 54:
                        out = packet(0, 55, b"lab\0")
                    elif command == 0:
                        out = packet(0, 0, struct.pack("<4I", 3, *PIXELS))
                    elif command == 1:
                        out = packet(index, 1, descriptor(index))
                    elif command == 1100 and index in PIXELS and not body:
                        self.modes.append(index)
                    elif command == 1050:
                        n = PIXELS[index]
                        if len(body) != 6 + 4 * n or body[:6] != struct.pack(
                            "<IH", len(body), n
                        ):
                            raise ValueError("Invalid SDK color frame")
                        self.frames.append((index, body[6:]))
                    elif command != 50:
                        raise ValueError(f"Unexpected SDK command {command}")
                    conn.sendall(
                        out + packet(index, 10, struct.pack("<II", command, 0))
                    )
                    if command == 1 and index == 11:
                        self.ready.set()
            except (EOFError, ConnectionError):
                if not self.stopping.is_set():
                    raise


@contextmanager
def client(bench):
    with (
        socket.create_connection(bench.address, timeout=0.75) as sock,
        sock.makefile("rb") as stream,
    ):
        bench.verify(sock)
        sock.setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)

        def exchange(index, command, body=b""):
            sock.sendall(packet(index, command, body))
            result = None
            if command in (40, 0, 1):
                device, reply, result = receive(stream)
                if (device, reply) != (index, command):
                    raise RuntimeError("Unexpected SDK response")
                if command == 40 and receive(stream) != (0, 51, b"OpenRGB 1.1\0"):
                    raise RuntimeError("Unexpected SDK server")
            if receive(stream) != (index, 10, struct.pack("<II", command, 0)):
                raise RuntimeError("Invalid SDK acknowledgment")
            return result

        if exchange(0, 40, VERSION) != VERSION:
            raise RuntimeError("SDK 6 required")
        count, *ids = struct.unpack("<4I", exchange(0, 0))
        if count != 3 or len(set(ids)) != 3:
            raise RuntimeError("Unexpected inventory")
        expected = {descriptor(index, remote=True): index for index in PIXELS}
        mapping = {expected.pop(exchange(device, 1)): device for device in ids}
        yield sock, mapping, exchange


@contextmanager
def server(port=0):
    """Verified server on an ephemeral port or port 6742 reserved for the native client test."""
    if port not in (0, 6742):
        raise ValueError(port)
    archive = LOCAL / "portable.zip"
    if hashlib.sha256(archive.read_bytes()).hexdigest() != SHA256:
        raise RuntimeError("Archive differs from the benchmark archive")
    ROOT.mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory(dir=ROOT) as tmp, socket.socket() as listener:
        work = Path(tmp)
        with zipfile.ZipFile(archive) as package:
            package.extractall(work)
        exe = work / "OpenRGB Windows 64-bit/OpenRGB.exe"
        config = work / "OpenRGB"
        config.mkdir()
        (config / "OpenRGB.json").write_text(
            '{"Server":{"all_controllers":true}}', encoding="utf-8"
        )
        listener.setsockopt(socket.SOL_SOCKET, socket.SO_EXCLUSIVEADDRUSE, 1)
        listener.bind((HOST, 0))
        listener.listen(1)
        listener.settimeout(8)
        fixture = listener.getsockname()
        with socket.socket() as probe:
            probe.setsockopt(socket.SOL_SOCKET, socket.SO_EXCLUSIVEADDRUSE, 1)
            probe.bind((HOST, port))
            address = probe.getsockname()
        if fixture[1] == 6742 or (not port and address[1] == 6742):
            raise RuntimeError("Reserved port")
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
            "--client",
            f"{HOST}:{fixture[1]}",
        ]
        with (
            (ROOT / f"server-{port}.log").open("wb") as log,
            ThreadPoolExecutor(1) as pool,
        ):
            child = subprocess.Popen(
                args,
                cwd=work,
                env={**os.environ, "APPDATA": tmp},
                creationflags=subprocess.CREATE_NO_WINDOW,
                stdin=subprocess.DEVNULL,
                stdout=log,
                stderr=subprocess.STDOUT,
            )
            bench = None
            try:
                bench = Bench(psutil.Process(child.pid), address, fixture)
                worker = pool.submit(bench.serve, listener)
                for _ in range(80):
                    if worker.done():
                        worker.result()
                    if child.poll() is not None or visible(child.pid):
                        raise RuntimeError("Could not start in headless mode")
                    if bench.ready.is_set() and any(
                        c.status == "LISTEN" for c in bench.proc.net_connections()
                    ):
                        bench.verify()
                        break
                    time.sleep(0.1)
                else:
                    raise TimeoutError("Server unavailable")
                with client(bench):
                    pass
                yield bench
            finally:
                if bench:
                    bench.stopping.set()
                if child.poll() is None:
                    child.terminate()
                child.wait(timeout=10)
                if psutil.pid_exists(child.pid):
                    raise RuntimeError("Could not confirm process exit")
            worker.result()
    if any(
        c.status == "LISTEN" and c.laddr in (address, fixture)
        for c in psutil.net_connections(kind="tcp")
    ):
        raise RuntimeError("A benchmark port is still listening")


class Memory(ctypes.Structure):
    # PROCESS_MEMORY_COUNTERS_EX2 is available on recent Windows 11 versions.
    _fields_ = [("cb", ctypes.c_ulong), ("faults", ctypes.c_ulong)] + [
        (name, ctypes.c_size_t)
        for name in (
            "peak_rss",
            "rss",
            "peak_paged",
            "paged",
            "peak_nonpaged",
            "nonpaged",
            "pagefile",
            "peak_pagefile",
            "private",
            "private_ws",
            "shared_commit",
        )
    ]


def sample(pid):
    kernel = ctypes.windll.kernel32
    kernel.OpenProcess.restype = ctypes.c_void_p
    handle = ctypes.c_void_p(kernel.OpenProcess(0x1000, False, pid))
    if not handle:
        raise ctypes.WinError()
    try:
        counters = Memory(ctypes.sizeof(Memory))
        if not ctypes.windll.psapi.GetProcessMemoryInfo(
            handle, ctypes.byref(counters), counters.cb
        ):
            raise ctypes.WinError()
        if not 0 < counters.private_ws <= counters.rss:
            raise RuntimeError("Private working set unavailable")
        return counters
    finally:
        kernel.CloseHandle(handle)


def measure(bench, connection, fps, seconds):
    sock, mapping, exchange = connection
    bench.verify(sock)
    samples = []
    offset = len(bench.frames)
    expected = []
    before = cpu(bench.proc)
    start = time.perf_counter()
    for frame in range(seconds * fps):
        for index, count in PIXELS.items():
            if not offset and frame == 0:
                exchange(mapping[index], 1100)
            color = struct.pack("<HBB", offset // 3 + frame, index, 0)
            data = color * count
            expected.append((index, data))
            exchange(
                mapping[index], 1050, struct.pack("<IH", 6 + len(data), count) + data
            )
        if (frame + 1) % fps == 0:
            samples.append(sample(bench.proc.pid))
            if visible(bench.proc.pid) or bench.proc.children():
                raise RuntimeError("Unexpected window or child process")
        time.sleep(max(0, start + (frame + 1) / fps - time.perf_counter()))
    elapsed = time.perf_counter() - start
    delta = cpu(bench.proc) - before
    if bench.frames[offset:] != expected or bench.modes != list(PIXELS):
        raise RuntimeError("Simulated frames missing, corrupted or out of order")
    if elapsed > seconds * 1.02:
        raise RuntimeError(f"Could not sustain {fps} fps ({elapsed:.3f} s)")
    result = {
        "elapsed_s": round(elapsed, 4),
        "cpu_s": round(delta, 6),
        "cpu_total_pct": round(100 * delta / elapsed / CPUS, 6),
        "verified_frames": len(expected) // 3,
        "verified_packets": len(expected),
        "fps": round(seconds * fps / elapsed, 3),
    }
    for field in ("rss", "private_ws", "private"):
        values = [getattr(item, field) / 2**20 for item in samples]
        result[field + "_mib_median"] = round(statistics.median(values), 3)
        result[field + "_mib_max"] = round(max(values), 3)
    print(result, flush=True)
    return result


def main():
    report = {
        "started_utc": datetime.datetime.now(datetime.UTC).isoformat(),
        "archive": URL,
        "sha256": SHA256,
        "server": "OpenRGB 1.1",
        "sdk": 6,
        "logical_cpus": CPUS,
        "warmup_each_s": WARMUP,
        "memory_samples_hz": 1,
        "scope": "OpenRGB only, no UI or detection, 127.0.0.1. SDK relay to two simulated 10-LED RAM modules and one simulated 2-LED GPU. Prisme-equivalent Python client and simulator excluded.",
        "memory": "rss = total working set, private_ws = private working set, private = private commit.",
    }
    with server() as bench, client(bench) as connection:
        for fps in (20, 60):
            measure(bench, connection, fps, WARMUP)
            report[f"stream_{fps}fps"] = [
                measure(bench, connection, fps, SECONDS) for _ in range(3)
            ]
    report["process_and_listeners_gone"] = True
    Path("proof/openrgb-flux-04.json").write_text(
        json.dumps(report, ensure_ascii=False, indent=2) + "\n",
        encoding="utf-8",
    )


if __name__ == "__main__":
    main()
