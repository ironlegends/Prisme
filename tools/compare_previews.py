"""Compare two sets of recorded RGB previews without accessing the desktop.

Local analysis example using Python and NumPy

    python tools/compare_previews.py reference.npz prisme02.npz \
        prisme02-led.npy profile.json --avant bandes-v01-ok.npz

Each NPZ contains the test patterns (ref), their rendered previews (samples,
20 RGB frames at 160 × 100), moving and the sampling positions (timings).
The NPY contains at least 20 rows of RGB values for 39 keys and 10 segments.
Raw files stay local. Only statistics are printed.
"""

import argparse
import json
from pathlib import Path

import numpy as np


def metrics(a, b):
    residuals = np.abs(a.astype(np.float64) - b)
    return {name: round(float(value), 4) for name, value in (
        ("mae", residuals.mean()), ("p95", np.percentile(residuals, 95)),
        ("max", residuals.max()),
    )}


def mask_preview():
    # Rounded corners and zoom control in the reference preview.
    keep = np.ones((100, 160), dtype=bool)
    keep[90:, 135:] = False
    for y in (0, 96):
        for x in (0, 156):
            keep[y:y + 4, x:x + 4] = False
    return keep


def keyboard():
    """LED positions in the six BlackWidow V4 X rows, in USB order."""
    rows = (
        [0, 1, 3, 4, 5, 6, *range(8, 19)],
        [*range(15), *range(16, 23)],
        [*range(15), *range(16, 23)],
        [*range(15), 19, 20, 21],
        [*range(13), 13, 17, 19, 20, 21, 22],
        [0, 1, 2, 3, 8, *range(12, 19), 19, 21],
    )
    return [(x, y) for y, row in enumerate(rows) for x in row]


def expected(samples, profile, keep):
    # Reference inferred from the preview. No SignalRGB reports read from the bus.
    p = profile["profile"]
    z = p["zones"]["keyboard"]
    assert z["degrees"] == 0 and p["brightness"] == profile["govee"]["brightness"] == 100
    points = keyboard()
    assert len(points) == 112
    out, valid = [], []
    for i in range(39):
        u, v = points[i * len(points) // 39]
        x = np.clip((z["x"] + (u + .5) * z["sx"]) / 2 - .5, 0, 159)
        y = np.clip((z["y"] + (v + .5) * z["sy"]) / 2 - .5, 0, 99)
        a, b = int(x), int(y)
        right, below = min(a + 1, 159), min(b + 1, 99)
        valid.append(keep[b:below + 1, a:right + 1].all())
        def row(j):
            return (1 - (x - a)) * samples[:, j, a] + (x - a) * samples[:, j, right]
        out.append((1 - (y - b)) * row(b) + (y - b) * row(below))
    for x, y, w, h in profile["govee"]["areas"]:
        xs = slice(x * 160 // 12, (x + w) * 160 // 12)
        ys = slice(y * 100 // 9, (y + h) * 100 // 9)
        valid.append(keep[ys, xs].all())
        out.append(samples[:, ys, xs].mean(axis=(1, 2)))
    return np.floor(np.stack(out, axis=1) + .5), np.array(valid)


def compare(ref, new, led, profile, old=None):
    keep = mask_preview()
    assert np.array_equal(ref["ref"], new["ref"])
    a, b = ref["samples"], new["samples"]
    assert a.shape == b.shape == (20, 100, 160, 3)
    frames = ref["moving"]
    assert frames.shape == new["moving"].shape == (124, 100, 160, 3)
    assert np.array_equal(ref["timings"][:, 0], new["timings"][:, 0])
    result = {"validPixels": int(keep.sum()), "totalPixels": keep.size}
    for name, s in (("solids", slice(5)), ("edges", slice(5, 8)),
                    ("videoStill", slice(8, 20)), ("allStill", slice(None))):
        result[name] = metrics(a[s, keep], b[s, keep])
    result["stillUnmasked"] = metrics(a, b)
    result["motion"] = metrics(frames[:, keep], new["moving"][:, keep])
    result["motionUnmasked"] = metrics(frames, new["moving"])
    target, valid = expected(a, profile, keep)
    for name, s in (("keyboard", slice(39)), ("govee", slice(39, 49))):
        key = valid[s]
        data = {"valid": int(key.sum()), "total": int(key.size)}
        result[name] = data
        def add(version, actual):
            assert actual.shape == target.shape
            data[version] = metrics(target[:, s][:, key], actual[:, s][:, key])
            data[version + "Unmasked"] = metrics(target[:, s], actual[:, s])
        add("v02", led[:20])
        if old is not None:
            assert np.array_equal(old["ref"], ref["ref"])
            add("v01", old["samples"][:, 0, :49])
    return result


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for key in ("reference", "prisme", "led", "profile", "--avant"):
        parser.add_argument(key, type=Path)
    args = parser.parse_args()
    print(json.dumps(compare(np.load(args.reference), np.load(args.prisme),
                            np.load(args.led), json.loads(args.profile.read_text("utf-8-sig")),
                            np.load(args.avant) if args.avant else None), indent=2))
