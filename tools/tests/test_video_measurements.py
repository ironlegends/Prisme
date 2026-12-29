"""Check comparisons offline without duplicating the reference run."""

import sys
import unittest
from pathlib import Path
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))  # tools/
import compare_video
from preview_fingerprint import compare, video


class SeriesTests(unittest.TestCase):
    def test_secondary_target_is_explicit_and_handles_negative_coordinates(self):
        main = (0, 0, 1920, 1080)
        left = (-1920, -25, 0, 1055)
        self.assertEqual(video.origin([left, main], 1), (0, 0))
        self.assertEqual(video.origin([left, main], 2), (-1920, -25))
        with self.assertRaises(RuntimeError):
            video.origin([main], 2)
        with self.assertRaises(RuntimeError):
            video.origin([main, left, (1920, 0, 3840, 1080)], 2)
        with self.assertRaises(RuntimeError):
            video.origin([main, (1920, 0, 4480, 1440)], 2)

    def test_reference_is_used_only_for_signal(self):
        root = Path(__file__).resolve().parents[2] / "proof" / "video"
        paths = []

        def lookup(path):
            paths.append(path)
            return read(root / path.parent.name / path.name)

        read = compare_video.read
        expected = compare_video.report(root)
        with patch.object(compare_video, "read", lookup):
            result = compare_video.report(Path("actuel"), Path("archive"))
        self.assertEqual(expected, result)
        self.assertEqual(len(paths), 12)
        for path in paths:
            self.assertEqual(
                path.parts[0],
                "archive" if path.parent.name == "SignalRgb" else "actuel",
            )

    def test_unequal_or_missing_frames_are_never_identical(self):
        frames = {str(i): str(i) for i in range(20)}
        first = {
            "video_sha256": "fixture",
            "canvas": [160, 100],
            "channels": "RGB8",
            "frames": frames,
        }
        changed = dict(first, frames=dict(frames))
        self.assertEqual(compare(first, changed)["identical"], 20)
        changed["frames"]["3"] = "different"
        self.assertEqual(compare(first, changed)["differences"], ["3"])
        changed["frames"].pop("3")
        with self.assertRaises(ValueError):
            compare(first, changed)
        with self.assertRaises(ValueError):
            compare(first, dict(first, canvas=[100, 160]))


if __name__ == "__main__":
    unittest.main()
