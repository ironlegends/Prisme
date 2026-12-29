# Offline measurement fixtures

This directory contains 42 JSON inputs for [measurement checks](../tools/tests/test_openrgb_measurements.py), [video comparisons](../tools/tests/test_video_measurements.py), the Rust capture test and the [historical report](../tools/report.py). The tests read these records without starting a player or sending device commands.

- `mesures/` holds the counters and executable digest for nine CPU and memory samples and four GPU runs. From the repository root, run `python tools/report.py` to read them. These measurements are separate from the 0.7.0 comparison.
- `video/` holds six timing series, run summaries and the comparison result. `video-04/` holds 20 frame digests.
- `video-05/` and `video-06/` hold CPU, memory, playback and transfer counters. The network observations count socket types by process.
- The installation, session and validation records retain only fields needed for comparisons and the release version where available. The session and offscreen replay use a SHA-256 digest of the original revision identifier to compare source identity.

The original recordings, local profiles and raw logs are excluded. These historical fixtures do not benchmark a new release. For scope and limits see [Validation](../docs/validation/README.md).
