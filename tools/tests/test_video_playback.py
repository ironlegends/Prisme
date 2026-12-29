"""Checks without a display, real process or GPU counters."""

from importlib.util import module_from_spec, spec_from_file_location
from pathlib import Path
from types import SimpleNamespace
import unittest
from unittest.mock import MagicMock, patch


spec = spec_from_file_location("video_playback", Path(__file__).resolve().parents[1] / "video-playback.py")
video = module_from_spec(spec)
spec.loader.exec_module(video)


class VideoTests(unittest.TestCase):
    def test_timing_and_sampling(self):
        clock = 10.0
        frames = []

        def sleep(seconds):
            nonlocal clock
            clock += seconds

        capture = MagicMock()
        capture.read.return_value = (True, None)
        process = MagicMock()
        process.cpu_times.return_value = SimpleNamespace(user=2, system=1)
        process.memory_info.return_value = SimpleNamespace(rss=2**20, private=2**21)
        samples = []
        with (patch.object(video.cv2, "VideoCapture", return_value=capture),
              patch.object(video, "time", SimpleNamespace(perf_counter=lambda: clock, sleep=sleep))):
            result = video.playback("factice", lambda _: frames.append(clock), process, samples)
        capture.release.assert_called_once()
        self.assertEqual(len(frames), 1239)
        self.assertEqual(result, dict(frames=1239, elapsed=49.52, lateOver40=0, p95Ms=0))
        self.assertEqual(len(samples), 207)
        for index, sample in enumerate(samples):
            self.assertAlmostEqual(sample[0], (1 + 6 * index) / 25)
            self.assertEqual(sample[1:], [3, 1, 2, None])

    def test_process_summary(self):
        samples = [[0.04, 1, 11, 30, None], [0.28, 1.01, 14, 20, None],
                   [0.52, 1.06, 12, 51, None]]
        with patch.object(video.os, "cpu_count", return_value=4):
            result = video.summary("Prisme", "test", 2, samples, {}, None)
        self.assertEqual(result, dict(process="Prisme", sha256="test", video_sha256=video.VIDEO_SHA256,
                                      series=2, processors=4, samples=3, elapsed=0.48, cpuPct=3.125,
                                      residentMiB=12, privateMiB=30, maxResident=14, playback={}, gpu=None))

    def test_invalid_video_before_process_lookup(self):
        with patch.object(video, "active_process") as lookup:
            with self.assertRaisesRegex(RuntimeError, "SHA-256"):
                video.measure(SimpleNamespace(video=Path(__file__)))
            lookup.assert_not_called()


if __name__ == "__main__":
    unittest.main()
