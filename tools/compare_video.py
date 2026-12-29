"""Verify the reference runs and summarize three runs per program.

Usage
    python tools/compare_video.py proof/video
"""
from pathlib import Path
import argparse
import json
import math
from statistics import median


def check(condition, message):
    if not condition:
        raise ValueError(message)


def read(path):
    return json.loads(path.read_text(encoding="utf-8-sig"))


def report(root, reference=None):
    result = {}
    video = set()
    processors = set()
    for name in ("SignalRgb", "Prisme"):
        summary = []
        hashes = set()
        for n in (1, 2, 3):
            source = reference if reference is not None and name == "SignalRgb" else root
            folder = source / name
            item = read(folder / f"{n}.json")
            rows = read(folder / f"{n}-samples.json")
            note = f"{name} · run {n}"
            video.add(item["video_sha256"])
            hashes.add(item["sha256"])
            processors.add(item["processors"])
            check((item["process"], item["series"]) == (name, n), note)
            check(len(rows) == item["samples"] == 207, note)
            check(all(len(row) == 5 and all(isinstance(x, (float, int)) and math.isfinite(x)
                      for x in row[:4]) and (row[4] is None or isinstance(row[4], int))
                      for row in rows), note)
            check(all(a[0] < b[0] and a[1] <= b[1] for a, b in zip(rows, rows[1:])), note)
            elapsed = rows[-1][0] - rows[0][0]
            pct = (rows[-1][1] - rows[0][1]) / elapsed / item["processors"] * 100
            check(round(elapsed, 3) == item["elapsed"] and round(pct, 4) == item["cpuPct"], note)
            for k, index in (("residentMiB", 2), ("privateMiB", 3)):
                check(round(median(row[index] for row in rows), 2) == item[k], note)
            check(round(max(row[2] for row in rows), 2) == item["maxResident"], note)
            check(item["playback"]["frames"] == 1239 and 49.3 <= elapsed <= 49.8, note)
            check(item["gpu"] is not None and item["gpu"]["samples"] >= 5, note)
            summary.append(item)
        check(len(hashes) == 1, f"{name} changed between runs")
        result[name] = {
            k: median(item[k] for item in summary)
            for k in ("cpuPct", "residentMiB", "privateMiB")
        }
        result[name].update({
            k: median(item["gpu"][k] for item in summary)
            for k in ("engine3dPct", "dedicatedMiB", "sharedMiB")
        })
        result[name]["lateOver40"] = sum(item["playback"]["lateOver40"] for item in summary)
    check(video == {"4a3db1b65f8959ad3598075506ff8853afad8724493447c18d406da514320a65"},
          "Video does not match the reference file.")
    check(len(processors) == 1, "Logical processor counts differ.")
    result["reductionPct"] = {
        k: round(100 * (1 - result["Prisme"][k] / ref), 2)
        for k, ref in result["SignalRgb"].items() if k != "lateOver40" and ref
    }
    return result


if __name__ == "__main__":
    args = argparse.ArgumentParser(description=__doc__)
    args.add_argument("dossier", type=Path)
    args.add_argument("--reference", type=Path,
                      help="directory containing previous SignalRgb runs")
    values = args.parse_args()
    print(json.dumps(report(values.dossier, values.reference), indent=2))
