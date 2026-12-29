"""Test pattern sources and validation of historical rendering fingerprints.

Imported by verify_render.py and tests. No command-line interface.
Requires OpenCV, NumPy and psutil. No screen access.
"""

from importlib.util import module_from_spec, spec_from_file_location
from pathlib import Path

import cv2
import numpy as np
spec = spec_from_file_location(
    "video_playback", Path(__file__).with_name("video-playback.py")
)
video = module_from_spec(spec)
spec.loader.exec_module(video)


def sources(path):
    # Decode sequentially to avoid ambiguous seeks when selecting frames.
    for rgb in [(30, 155, 80), (179, 115, 54), (56, 118, 189), (146, 146, 146)]:
        yield (
            "uni-" + "-".join(map(str, rgb)),
            np.full((1080, 1920, 3), rgb[::-1], np.uint8),
            rgb,
        )
    for n in range(4):
        img = np.full((1080, 1920, 3), (103, 51, 14), np.uint8)
        selection = [np.s_[:, :200], np.s_[:160, :], np.s_[:, -200:], np.s_[-160:, :]][
            n
        ]
        img[selection] = (55, 113, 227)
        yield f"bord-{n}", img, None
    reel = cv2.VideoCapture(str(path))
    try:
        for n in range(1151):
            success, img = reel.read()
            if not success:
                raise ValueError("Cannot decode video.")
            if n % 100 == 50:
                yield f"nasa-{n:04d}", img, None
    finally:
        reel.release()


def compare(before, after):
    for field in ("video_sha256", "canvas", "channels"):
        if before[field] != after[field]:
            raise ValueError(f"Incompatible references for {field}.")
    a = before["frames"]
    b = after["frames"]
    if len(a) != 20 or a.keys() != b.keys():
        raise ValueError("Both runs must cover the same 20 frames.")
    return {
        "compared": len(a),
        "identical": sum(a[k] == b[k] for k in a),
        "differences": [k for k in a if a[k] != b[k]],
    }
