"""Hardware-free checks of Prisme 0.5 and 0.6 measurements. No desktop capture."""
import json
from pathlib import Path
import unittest

PROOF = Path(__file__).resolve().parents[2] / "proof"


def data(path):
    return json.loads((PROOF / path).read_bytes())


def cost(result):
    return {
        "cpu": round(sum(result[x]["cpuPct"] for x in ("Prisme", "OpenRGB")), 4),
        "resident": round(sum(result[x]["residentMiB"] for x in ("Prisme", "OpenRGB")), 2),
        "gpu_fps": round(result["delta"]["frames"][0] / result["counter_seconds"], 4),
    }


class Video(unittest.TestCase):
    def test_measurements_use_the_same_video_and_account_for_each_transfer(self):
        reference = data("video-04/canevas-04.json")["video_sha256"]
        for name in (
            "video-05/local-rtx-usb.json",
            "video-05/local-rtx-ram-usb.json",
            "video-05/optimise-rtx-ram-usb.json",
            "video-06/rtx-ram-usb.json",
            "video-06/0.6.1/rtx-ram-usb.json",
        ):
            with self.subTest(name=name):
                r = data(name)
                self.assertEqual(r["video_sha256"], reference)
                self.assertFalse(r["lamp"])
                self.assertEqual((r["screen"], r["usb"], r["logical_cpus"]), (1, 5, 20))
                self.assertEqual(r["playback"]["frames"], 1239)
                self.assertEqual(r["playback"]["lateOver40"], 0)
                self.assertEqual(set(r["first"]), set(r["last"]))
                self.assertEqual(set(r["first"]), set(r["delta"]))
                for key, after in r["last"].items():
                    before = r["first"][key]
                    delta = ([b - a for a, b in zip(before, after, strict=True)]
                             if isinstance(after, list) else after - before)
                    self.assertEqual(delta, r["delta"][key])
                d = r["delta"]
                self.assertEqual(len(d["usb"]), 5)
                self.assertTrue(all(v > 0 for v in d["usb"]))
                gpu, a, b = d["frames"]
                self.assertEqual(d["writes"], [4 * gpu, a, b])
                # The private worker filters duplicates independently from 0.6.1 on.
                if name != "video-06/0.6.1/rtx-ram-usb.json":
                    self.assertEqual(d["frames"], [gpu] * r["kit"] + [0] * (3 - r["kit"]))
                for i in range(r["kit"]):
                    self.assertTrue(0 < d["changes"][i] <= d["frames"][i])

    def test_release_and_quoted_result(self):
        old = data("video-05/local-rtx-ram-usb.json")
        current = data("video-05/optimise-rtx-ram-usb.json")
        installed = data("installation-05.json")
        self.assertEqual(current["prisme_sha256"], installed["sha256"])
        self.assertEqual(current["module_sha256"], installed["moduleSHA256"])
        self.assertEqual((current["kit"], old["kit"]), (3, 3))
        self.assertTrue(all(installed["checks"].values()))
        self.assertEqual(installed["activePcOutputs"], current["kit"] + current["usb"])
        before, after = cost(old), cost(current)
        self.assertEqual(round(after["gpu_fps"] / before["gpu_fps"], 2), 2.21)
        self.assertEqual(round(after["gpu_fps"], 2), 19.76)
        self.assertEqual((after["cpu"], after["resident"]), (0.6621, 78.96))
        baseline = data("video/mediane.json")["SignalRgb"]
        self.assertEqual(round(100 * (1 - after["resident"] / baseline["residentMiB"]), 1), 84.9)
        self.assertEqual(round(100 * (1 - after["cpu"] / baseline["cpuPct"]), 1), 79.8)

    def test_live_06_uses_the_release_and_the_same_private_module(self):
        current = data("video-06/rtx-ram-usb.json")
        previous = data("video-05/optimise-rtx-ram-usb.json")
        self.assertEqual(current["prisme_sha256"], data("validation-06.json")["release_sha256"])
        self.assertNotEqual(current["prisme_sha256"], previous["prisme_sha256"])
        self.assertEqual(current["module_sha256"], previous["module_sha256"])
        self.assertEqual(current["kit"], 3)
        for i in (1, 2, 3):
            signal = data(f"video/SignalRgb/{i}.json")
            self.assertEqual(signal["video_sha256"], current["video_sha256"])
            self.assertEqual(signal["processors"], current["logical_cpus"])
            self.assertEqual(signal["samples"], current["samples"])
        self.assertEqual(current["network"]["polls"], 12)
        self.assertEqual(current["network"]["modes"], [])
        self.assertLessEqual(current["sample_seconds"], current["counter_seconds"])
        measured = cost(current)
        self.assertEqual(round(measured["gpu_fps"], 2), 19.46)
        self.assertEqual((measured["cpu"], measured["resident"]), (0.6874, 74.35))
        baseline = data("video/mediane.json")["SignalRgb"]
        self.assertEqual(round(100 * (1 - measured["cpu"] / baseline["cpuPct"]), 1), 79.0)
        self.assertEqual(round(100 * (1 - measured["resident"] / baseline["residentMiB"]), 1), 85.8)

    def test_filtered_targets_report_independent_updates_and_confirmed_writes(self):
        before = data("video-06/rtx-ram-usb.json")
        after = data("video-06/0.6.1/rtx-ram-usb.json")
        for key in ("module_sha256", "video_sha256", "logical_cpus", "screen", "kit", "usb", "lamp", "samples"):
            self.assertEqual(before[key], after[key])
        self.assertNotEqual(after["prisme_sha256"], before["prisme_sha256"])
        self.assertEqual(after["prisme_sha256"], data("video-06/0.6.1/session.json")["release_sha256"])
        self.assertEqual(after["network"], {"modes": [], "polls": 12})
        self.assertLess(abs(before["counter_seconds"] - after["counter_seconds"]), 0.1)
        self.assertEqual(after["delta"]["frames"], [738, 949, 951])
        self.assertEqual(after["delta"]["changes"], [734, 948, 950])
        old, new = (sum(r["delta"]["writes"]) for r in (before, after))
        self.assertEqual((old, new), (5874, 4852))
        self.assertEqual(round(100 * (1 - new / old), 1), 17.4)
        metrics = cost(after)
        self.assertEqual((metrics["cpu"], metrics["resident"]), (0.7017, 78.12))
        reference = data("video/mediane.json")["SignalRgb"]
        self.assertEqual(round(100 * (1 - metrics["cpu"] / reference["cpuPct"]), 1), 78.5)
        self.assertEqual(round(100 * (1 - metrics["resident"] / reference["residentMiB"]), 1), 85.1)

    def test_desktop_bus_rates_use_their_own_counter_windows(self):
        session = data("video-06/0.6.1/session.json")
        self.assertTrue(all(session["checks"].values()))
        rates = []
        for version, prefix in (("0.6.0", "video-06"), ("0.6.1", "video-06/0.6.1")):
            clip = data(f"{prefix}/rtx-ram-usb.json")
            interval = session["post_playback"][version]
            end = interval["counters_after_sampling"]
            self.assertEqual(clip["module_sha256"], session["module_sha256"])
            self.assertEqual(interval["active_outputs"], clip["usb"] + clip["kit"])
            self.assertGreater(interval["approximate_seconds"], 120)
            self.assertGreater(end["dxgi"], clip["last"]["dxgi"])
            for key in ("writes", "frames", "changes"):
                self.assertTrue(all(a <= b for a, b in zip(clip["last"][key], end[key], strict=True)))
            gpu, a, b = end["frames"]
            self.assertEqual(end["writes"], [4 * gpu, a, b])
            self.assertEqual(end["changes"][1:], clip["last"]["changes"][1:])
            writes = sum(end["writes"]) - sum(clip["last"]["writes"])
            rates.append(writes / interval["approximate_seconds"])
        self.assertEqual([round(n, 2) for n in rates], [63.43, 5.68])
        self.assertEqual(round(100 * (1 - rates[1] / rates[0]), 1), 91.0)

    def test_minimized_desktop_cost(self):
        totals = []
        for directory in ("video-06", "video-06/0.6.1"):
            r = data(f"{directory}/background.json")
            self.assertEqual((r["samples"], r["sample_seconds"], r["logical_cpus"]), (61, 180, 20))
            apps = (r["Prisme"], r["OpenRGB"])
            cpu = sum(app["cpuPct"] for app in apps)
            memory = sum(app["residentMiB"]["median"] for app in apps)
            totals.append((round(cpu, 4), round(memory, 2)))
        self.assertEqual(totals, [(0.2544, 74.18), (0.1142, 78.60)])
        self.assertEqual(round(100 * (1 - totals[1][0] / totals[0][0]), 1), 55.1)

    def test_offscreen_replay_records_the_same_clip_and_no_device_writes(self):
        replay = data("video-06/0.6.1/offscreen.json")
        clip = data("video-06/0.6.1/rtx-ram-usb.json")
        session = data("video-06/0.6.1/session.json")
        self.assertEqual(clip["video_sha256"], replay["video_sha256"])
        self.assertEqual(session["source_revision_sha256"], replay["source_revision_sha256"])
        self.assertTrue(replay["offscreen"])
        self.assertEqual(replay["physical_writes"], 0)
        samples = replay["samples"]
        self.assertEqual((samples, replay["compared_rgb_values"]), (992, samples * 24))
        self.assertEqual(replay["mismatch_count"], 0)
        self.assertEqual(replay["bus_writes_without_filter_model"], samples * 6)
        gpu, a, b = replay["selected_frames"]
        self.assertEqual(replay["bus_writes_with_filter_model"], 4 * gpu + a + b)
        pairs = zip(replay["selected_frames"], replay["changed_including_first"], strict=True)
        for selected, changed in pairs:
            self.assertTrue(0 < changed <= selected <= samples)

    def test_network_observations_cover_the_running_programs(self):
        targets = ("Prisme", "OpenRGB")
        for filename, apps in (
            ("reseau-05.json", (*targets, "FanSoftware")),
            ("reseau-final-05.json", (*targets, "FanSoftware")),
            ("video-06/network.json", targets),
            ("video-06/0.6.1/network.json", targets),
        ):
            with self.subTest(filename=filename):
                sample = data(filename)
                self.assertGreaterEqual(sample["elapsed_seconds"], 120)
                self.assertGreater(sample["polls"], 0)
                for app in apps:
                    self.assertEqual(sample["processes"][app]["present"], sample["polls"])
                    self.assertFalse(sample["processes"][app]["polls_by_socket_type"])


if __name__ == "__main__":
    unittest.main()
