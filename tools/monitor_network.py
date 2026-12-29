"""Sample visible sockets on Windows. Requires Python 3.11+ and psutil.

Starts no programs, opens no ports and records no addresses, identifiers or
packets. A bound UDP socket generally does not reveal its destination.

Usage: python tools/monitor_network.py --seconds 120 --period 0.5
"""
import argparse
from collections import Counter
from ipaddress import ip_address
import json
import socket
import time

import psutil


NAMES = ["Prisme", "OpenRGB", "SignalRgb", "SignalRgbService", "GoveeDesktop"]
ALLOWED = {name.casefold() + ".exe": name for name in NAMES}


def zone(address):
    ip = ip_address(address.split("%", 1)[0])
    ip = getattr(ip, "ipv4_mapped", None) or ip
    if ip.is_loopback:
        return "loopback"
    if ip.is_unspecified:
        return "wildcard"
    if ip.is_multicast:
        return "multicast"
    if ip.is_global:
        return "public"
    return "local_or_reserved"


def observe(seconds, period):
    before = time.monotonic()
    polls = 0
    samples = Counter()
    seen = {name: Counter() for name in NAMES}
    while True:
        processes = {
            p.pid: key for p in psutil.process_iter(["name"])
            if (key := ALLOWED.get((p.info["name"] or "").casefold()))
        }
        samples.update(set(processes.values()))
        modes = set()
        for row in psutil.net_connections(kind="inet"):
            if not (key := processes.get(row.pid)):
                continue
            family = "TCP" if row.type == socket.SOCK_STREAM else "UDP"
            peer = row.raddr or row.laddr
            where = zone(peer.ip) if peer else "unknown"
            kind = "peer" if row.raddr else "bound"
            modes.add((key, " ".join((family, row.status, kind, where))))
        for key, mode in modes:
            seen[key][mode] += 1
        polls += 1
        elapsed = time.monotonic() - before
        if elapsed >= seconds:
            break
        time.sleep(min(period, seconds - elapsed))
    return {
        "elapsed_seconds": round(elapsed, 3),
        "polls": polls,
        "processes": {k: {"present": samples[k], "polls_by_socket_type": dict(seen[k])}
                      for k in NAMES},
    }


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--seconds", type=int, default=90)
    parser.add_argument("--period", type=float, default=1.0)
    options = parser.parse_args()
    if not 1 <= options.seconds <= 600 or not 0.2 <= options.period <= 10:
        parser.error("Duration must be 1–600 s and interval 0.2–10 s.")
    print(json.dumps(observe(options.seconds, options.period), indent=2, sort_keys=True))
