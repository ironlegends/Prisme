"""Measure minimized lab resource usage without hardware or reading desktop images or titles."""

import json
import os
import sys
import time
from pathlib import Path

import psutil
from studio_windows import (
    button,
    choose,
    click,
    isolated,
    process,
    send,
    title,
    visible,
    wait_for,
)
from test_ui import show


def sample(app, seconds):
    def cpu():
        times = app.cpu_times()
        return times.user + times.system

    time.sleep(0.8)
    t0 = time.perf_counter()
    c0 = cpu()
    memory = []
    while time.perf_counter() - t0 < seconds:
        memory.append(app.memory_info().rss / 1048576)
        time.sleep(0.2)
    return {
        "seconds": round(time.perf_counter() - t0, 3),
        "cpu_host_pct": round(
            (cpu() - c0) * 100 / (time.perf_counter() - t0) / os.cpu_count(), 4
        ),
        "working_set_mib": round(sum(memory) / len(memory), 2),
    }


def run(exe, duration=5):
    with isolated(exe) as (h, _):
        app = psutil.Process(process(h))
        results = {}
        for name in ("Ambiance écran", "Dominos"):
            if name != "Ambiance écran":
                choose(h, 405, query=name)
            wait_for(lambda name=name: name in title(button(h, 405)))
            show(h, 6)
            wait_for(lambda: not visible(h))
            results[name] = sample(app, duration)
            send(h, 0x8004, 1, 0x202)
            wait_for(lambda: visible(h))
            wait_for(lambda name=name: name in title(button(h, 405)))
        click(h, 16)
        show(h, 6)
        wait_for(lambda: not visible(h))
        results["Pause"] = sample(app, duration)
    return results


if __name__ == "__main__":
    print(json.dumps(run(Path(sys.argv[1])), ensure_ascii=False, indent=2))
