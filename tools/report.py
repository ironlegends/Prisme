"""Summarize the nine main samples and GPU runs in proof/mesures.

Usage: python tools/report.py
Read-only. Writes the JSON summary to standard output.
"""
import json
from pathlib import Path
from statistics import median

proof = Path(__file__).resolve().parents[1] / "proof"
files = sorted((proof / "mesures").glob("*.json"))
series = [json.loads(path.read_text(encoding="utf-8-sig")) for path in files]
digests = {r["sha256"] for r in series}
assert len(digests) == 1
summary = {"sha256": next(iter(digests))}

def stats(rows, fields):
    output = {}
    for key in ("prisme", "signalRgb"):
        output[key] = {}
        for field in fields:
            items = [row[key][field] for row in rows]
            output[key][field] = {"min": min(items), "median": median(items), "max": max(items)}
    return output

for mode in ("Tray", "Screen", "Synthetic"):
    rows = [r for r in series if r.get("series") == mode]
    assert len(rows) == 3 and all(r["cores"] == 20 for r in rows)
    counts = stats(rows, ["wsMiB", "privateMiB", "cpuPct"])
    counts["residentReductionPct"] = round(100 * (1 - counts["prisme"]["wsMiB"]["median"] /
                                                    counts["signalRgb"]["wsMiB"]["median"]), 1)
    if mode != "Tray":
        samples = [r["run"] for r in rows]
        assert all(s["physical_updates"] == 0 and s["samples"] == 513 and s["govee_segments"] == 10
                   and s["profiles"] == 16 and s["usb_reports_encoded"] == 30*s["cycles"] for s in samples)
        if mode == "Synthetic":
            assert all(s["pattern_changes"] == s["cycles"] for s in samples)
        counts["totals"] = {k:sum(s[k] for s in samples) for k in
                            ["cycles","usb_reports_encoded","over_budget","dxgi_frames","gdi_frames","pattern_changes"]}
        counts["averageMs"] = round(sum(s["average_ms"]*s["cycles"] for s in samples) /
                                    counts["totals"]["cycles"],3)
        counts["p95perRunMs"] = [round(s["p95_ms"],3) for s in samples]
    summary[mode] = counts
for enabled, label in [(True,"GpuSynthetic"),(False,"GpuDesktop")]:
    rows = [r for r in series if "series" not in r and r["run"]["synthetic"] == enabled]
    if rows:
        summary[label] = stats(rows, ["dedicatedMiB","sharedMiB","engine3dPct"])
        summary[label]["runs"] = len(rows)
print(json.dumps(summary,indent=2,ensure_ascii=False))

