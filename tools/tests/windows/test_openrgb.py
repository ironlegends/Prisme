"""Exercise Prisme's OpenRGB probe against a simulated SDK 6 server without hardware."""

import argparse
import json
import socket
import struct
import subprocess
from concurrent.futures import ThreadPoolExecutor
from contextlib import contextmanager
from pathlib import Path
from select import select

ADDRESS = ("127.0.0.1", 6742)
VERSION = struct.pack("<I", 6)


def string(value):
    data = value.encode() + b"\0"
    return struct.pack("<H", len(data)) + data


def descriptor(kind, model, location, labels):
    body = struct.pack("<I", kind)
    body += b"".join(string(s) for s in (model, "", "", "", "", location))
    # One per-LED Direct mode, no zones, then LEDs and their colors.
    body += struct.pack("<HI", 1, 0) + string("Direct")
    body += bytes(40) + struct.pack("<IHH", 1, 0, 0)
    count = struct.pack("<H", len(labels))
    body += count + b"".join(map(string, labels)) + count + bytes(4 * len(labels))
    body += bytes(6) + string("") + struct.pack("<I", 1) + b"\0"
    return struct.pack("<I", len(body) + 4) + body


def packet(index, command, body=b""):
    return struct.pack("<4sIII", b"ORGB", index, command, len(body)) + body


def serve(listener, case):
    def exchange(index, command, response, request=b""):
        expected = packet(index, command, request)
        received = stream.read(len(expected))
        if received != expected:
            raise AssertionError(
                f"Unexpected SDK request {received!r}, expected {expected!r}"
            )
        ack = packet(index, 10, struct.pack("<II", command, 0))
        conn.sendall(packet(index, command, response) + ack)

    devices = {}
    if case in {"compatible", "dedicated"}:
        ram = "Corsair Vengeance RGB Pro DDR4"
        gpu = "EVGA GeForce RTX 3080 FTW3 Ultra LHR"
        devices = {
            73: descriptor(1, ram, "SMBus, address 0x59", ["LED"] * 10),
            42: descriptor(2, gpu, "", ["Back Logo", "Front Logo"]),
            11: descriptor(1, ram, "SMBus, address 0x5B", ["LED"] * 10),
        }
        if case == "compatible":
            devices[99] = descriptor(1, ram, "SMBus, address 0x58", ["LED"] * 10)
    elif case == "gpu":
        devices[42] = descriptor(
            2, "EVGA GeForce RTX 3080 FTW3 Ultra LHR", "", ["Back Logo", "Front Logo"]
        )
    elif case == "direct":
        devices = {
            14: descriptor(4, "USB & Light", "Test", ["LED"] * 64),
            18: descriptor(3, "Cooler", "Test", ["LED"] * 4),
        }
    elif case == "malformed":
        devices = {42: b"\xff"}

    conn, _ = listener.accept()
    with conn, conn.makefile("rb") as stream:
        conn.settimeout(3)
        exchange(0, 40, VERSION, VERSION)
        exchange(0, 0, struct.pack(f"<I{len(devices)}I", len(devices), *devices))
        for index, data in devices.items():
            exchange(index, 1, data)
        if stream.read(1):
            raise AssertionError("Command after inventory")


@contextmanager
def sdk(case="compatible"):
    """Reserve the local port for one probe with no fallback to a real server."""
    if case not in {
        "compatible",
        "dedicated",
        "direct",
        "gpu",
        "empty",
        "malformed",
        "offline",
        "unused",
    }:
        raise ValueError(case)
    with socket.socket() as listener:
        listener.setsockopt(socket.SOL_SOCKET, socket.SO_EXCLUSIVEADDRUSE, 1)
        listener.bind(ADDRESS)
        if case == "offline":
            yield
            return
        listener.listen(1)
        if case == "unused":
            yield
        else:
            listener.settimeout(10)
            with ThreadPoolExecutor(max_workers=1) as pool:
                peer = pool.submit(serve, listener, case)
                yield
                peer.result()
        if select([listener], [], [], 0)[0]:
            raise AssertionError("Unexpected SDK connection")


def check(exe):
    exe = exe.resolve(strict=True)

    def call(case, *extra, error=None):
        with sdk(case):
            result = subprocess.run(
                [str(exe), "--openrgb", *extra],
                check=False,
                capture_output=True,
                timeout=8,
                creationflags=subprocess.CREATE_NO_WINDOW,
            )
            assert not result.stderr, result.stderr
            response = json.loads(result.stdout)
            assert result.returncode == int(error is not None), response
            if error:
                assert set(response) == {"error"}, response
                assert error in response["error"], response
            return response

    local = {"server": "127.0.0.1:6742", "sdk": 6, "direct_candidates": 0}
    compatible = {
        **local,
        "targets": ["gpu", "ram89", "ram91"],
        "points": 22,
        "other_count": 1,
    }
    assert call("compatible") == compatible
    assert call("gpu", "--capabilities") == {
        "sdk": 6,
        "controllers": [
            dict(id=42, kind=2, modes=1, active=0, direct=0, zones=0, leds=2)
        ],
    }
    assert call("dedicated") == {**compatible, "other_count": 0}
    assert call("empty") == {**local, "targets": [], "points": 0, "other_count": 0}
    assert call("direct") == {
        **local,
        "targets": [],
        "points": 0,
        "other_count": 2,
        "direct_candidates": 1,
    }
    call("offline", error="127.0.0.1:6742")
    call("malformed", error="SDK 6 data")
    call("unused", "--start", error="--help")
    print(
        "OK · compatible and empty inventories, missing server, invalid descriptor and rejected arguments"
    )


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("exe", type=Path)
    check(parser.parse_args().exe)
