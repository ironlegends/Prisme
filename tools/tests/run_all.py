"""Run everything that needs no hardware and no screen, then list what passed, failed and did not run.

Usage: python -X utf8 tools/tests/run_all.py [lint] [rust] [lab] [phone] [tools] [windows]
Without a group, all six run. The exit code is 1 when a step fails.
Windows open on a separate, invisible desktop: the screen and the mouse stay free.
A step whose tool is missing is reported as "not run" and never counts as passed.
Full logs go to target/tests/. Nothing changes in the installed Prisme, its settings or its devices.
"""

import ctypes as ct
import hashlib
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import time
from importlib.util import find_spec
from pathlib import Path
from uuid import UUID

ROOT = Path(__file__).resolve().parents[2]
TARGET = Path(os.environ.get("CARGO_TARGET_DIR", ROOT / "target")).resolve()
LOGS = TARGET / "tests"
WINDOWS = ROOT / "tools/tests/windows"
MOBILE = "tools/tests/mobile/"
SENSORS = "gpu-sensor cooling-lab"
APP = "mobile-trust-rgb-owner mobile-trust-thermal-owner"
LAB = APP + " mobile-trust-panel-lab"
# The owner build is the phone app with real fan speeds, which `cooling` compiles and never runs.
BUILDS = [("ordinary", "", False), ("owner", APP, True), ("phone lab", LAB, False),
          ("window tests", "studio-lab", False), ("sensor and simulated supervisor", SENSORS, False)]
BY_HAND = {
    "test_tray": "the notification area menu needs the real desktop",
    "test_openrgb_portable": "needs the official OpenRGB archive",
}
ASLEEP = "the PC is locked or its screen is off"
results = []


def step(name, *command, env=None, skip=None, expect="", stdout=None):
    """Run a command and keep its result. `skip`: why not to run it. `expect`: text its log must hold."""
    if not skip and not shutil.which(str(command[0])):
        skip = f"{command[0]} is missing"
    if skip:
        # On GitHub a missing tool is a broken check, not a limit of the PC.
        results.append((name, "missing" if "CI" in os.environ and skip.endswith("missing") else None, skip))
        print(f"–  {name}: not run, {skip}", flush=True)
        return False
    LOGS.mkdir(parents=True, exist_ok=True)
    log = LOGS / f"{len(results) + 1:02} {name}.log"
    start = time.monotonic()
    with log.open("wb") as out:
        try:
            code = subprocess.run([str(c) for c in command], cwd=ROOT, env={**os.environ, **(env or {})},
                                  stdin=subprocess.DEVNULL, stdout=stdout or out,
                                  stderr=out if stdout else subprocess.STDOUT, timeout=600).returncode
        except subprocess.TimeoutExpired:
            code = "too long"
    seconds = time.monotonic() - start
    text = log.read_text("utf-8", "replace")
    # A Node test that skips itself is not a success.
    if not code and ("\nℹ skipped 0" not in text and "\nℹ skipped " in text or expect not in text):
        code = "skipped"
    if code and "native Windows desktop unavailable" in text:
        return step(name, *command, skip=ASLEEP)
    ignored = sum(map(int, re.findall(r"; (\d+) ignored", text)))
    results.append((name, code, f"{seconds:.0f} s"))
    print(f"{'✗' if code else '✓'}  {name} · {seconds:.0f} s" + f" · {ignored} ignored" * bool(ignored), flush=True)
    if code:
        print("   " + "\n   ".join(text.splitlines()[-25:]) + f"\n   Log: {log}", flush=True)
    return not code


def cargo(name, verb, features="", *rest, cooling=False, trial=False, expect=""):
    env = {}
    if cooling or trial:
        # Empty modules: the code compiles and its tests run, but nothing can drive a fan.
        empty = TARGET / "empty-pawnio"
        empty.mkdir(parents=True, exist_ok=True)
        for module in ("IntelMSR.bin", "LpcIO.bin"):
            (empty / module).touch()
        env["PRISME_COOLING_DIR"] = str(empty)
    if trial:
        env["PRISME_COOLING_TRIAL"] = "1"
    chosen = ["--features", features] if features else []
    return step(name, "cargo", verb, "--locked", *chosen, *rest, env=env, expect=expect)


def lint():
    step("format", "cargo", "fmt", "--check")
    for name, features, cooling in BUILDS:
        cargo(f"clippy, {name}", "clippy", features, "--all-targets", "--", "-D", "warnings", cooling=cooling)


def rust():
    # The GPU sensor and the simulated fan supervisor. The tests of the window-test build are all in the phone lab.
    cargo("tests, ordinary", "test", SENSORS)
    cargo("tests, owner", "test", APP, cooling=True)
    cargo("check, cooling trial", "check", APP, "--bin", "prisme", trial=True)


def playwright():
    """Say what is missing to drive a browser, if anything. The tests look in the same places."""
    module = os.environ.get("PRISME_MOBILE_LAB_PLAYWRIGHT") or Path(
        os.environ.get("APPDATA", ""), "npm/node_modules/playwright/index.mjs")
    return None if Path(module).is_file() else "Playwright is missing"


def chrome():
    return playwright() or (None if Path(os.environ["ProgramFiles"], "Google/Chrome/Application/chrome.exe").is_file()
                            else "Chrome is missing")


def phone():
    for name, file in (("phone app", "mobile-app"), ("earlier phone page", "mobile-trust-client")):
        step(name, "node", "--test", "--test-reporter=spec", MOBILE + file + ".test.mjs", skip=playwright())


def test_program():
    """Build the phone lab tests, then return their program and its digest."""
    with tempfile.TemporaryFile() as messages:
        if not step("build, phone lab tests", "cargo", "test", "--locked", "--features", LAB,
                    "--no-run", "--message-format=json-render-diagnostics", stdout=messages):
            return None
        messages.seek(0)
        for line in messages:
            item = json.loads(line)
            if (item.get("executable") and item["profile"]["test"] and item["target"]["name"] == "prisme"):
                exe = Path(item["executable"])
                with exe.open("rb") as program:
                    return exe, hashlib.file_digest(program, "sha256").hexdigest()
    raise RuntimeError("Cargo did not report the phone lab test executable")


def lab():
    cargo("tests, phone lab", "test", LAB)
    cargo("trusted phones panel", "test", LAB, "--", "--ignored",
          "native_owner_actions_match_the_rendered_candidate_and_recovery_state",
          "owner_loopback_reaches_inert_studio_and_denies_after_failed_stop_or_save", expect="2 passed")
    skip = chrome()
    program = None if skip else test_program()
    skip = skip or (None if program else "the build failed")
    page = MOBILE + "mobile-trust-wire.e2e.mjs"
    for name, settings in (
        ("preview", {}),
        ("native desktop check", {"NATIVE_ARM": "1"}),
        ("studio and temperatures", {"STUDIO_FIXTURE": "1", "THERMAL_FIXTURE": "1"}),
        ("one simulated USB light", {"RGB_FIXTURE": "1"}),
    ):
        step(f"real server, {name}", "node", page, *(program or ()), "--product",
             env={"PRISME_TRUST_" + k: v for k, v in settings.items()}, skip=skip)
    step("real server, simulated private route", "node", page, *(program or ()), "--serve-preflight", skip=skip)
    step("read-only page", "node", MOBILE + "mobile-trust-presentation.e2e.mjs", *(program or ()), skip=skip)


def tools():
    python = [sys.executable, "-X", "utf8"]
    video = next((f"the Python module {m} is missing" for m in ("cv2", "numpy", "psutil") if not find_spec(m)), None)
    archive = None if (ROOT / ".local/openrgb04/portable.zip").is_file() else "needs the official OpenRGB archive"
    step("saved measurements", *python, "tools/tests/test_openrgb_measurements.py")
    step("video comparison", *python, "tools/tests/test_video_measurements.py", skip=video)
    step("video measurement", *python, "tools/tests/test_video_playback.py", skip=video)
    step("OpenRGB package", *python, "tools/tests/test_prepare_openrgb.py", skip=archive)
    step("cooling task", "pwsh", "-NoProfile", "-File", "tools/tests/test_cooling_task.ps1")
    step("updater", "pwsh", "-NoProfile", "-File", "tools/tests/test_update_local.ps1")
    step("first run", *python, WINDOWS / "hidden_desktop.py", "pwsh", "-NoProfile", "-File", "tools/build-start.ps1", "-Test")
    step("first phone pilot", "pwsh", "-NoProfile", "-File", MOBILE + "mobile-offline-acceptance.ps1", skip=chrome())


def asleep():
    """Prisme plays no macro or calibration on a locked PC or with the screen off. Say so when that is the case."""
    user, power, screen, token = ct.WinDLL("user32"), ct.WinDLL("powrprof"), [], ct.c_void_p()
    user.OpenInputDesktop.restype = ct.c_void_p
    desktop, name = ct.c_void_p(user.OpenInputDesktop(0, False, 1)), ct.create_unicode_buffer(128)
    user.GetUserObjectInformationW(desktop, 2, name, 256, None)
    user.CloseDesktop(desktop)

    @ct.WINFUNCTYPE(ct.c_ulong, ct.c_void_p, ct.c_ulong, ct.POINTER(ct.c_ubyte))
    def seen(_context, _kind, setting):
        screen.append(setting[20])  # The first byte after the GUID and the length.
        return 0
    call = (ct.c_void_p * 2)(ct.cast(seen, ct.c_void_p), None)
    display = UUID("2b84c20e-ad23-4ddf-93db-05ffbd7efca5").bytes_le  # GUID_SESSION_DISPLAY_STATUS
    power.PowerSettingRegisterNotification(display, 2, call, ct.byref(token))
    time.sleep(0.2)
    power.PowerSettingUnregisterNotification(token)
    return ASLEEP if name.value.lower() != "default" or screen[-1:] == [0] else None


def windows():
    if not cargo("build, window tests", "build", "studio-lab"):
        return
    # A copy, because another build can overwrite target/debug/prisme.exe.
    exe = TARGET / "tests/prisme-lab.exe"
    shutil.copyfile(TARGET / "debug/prisme.exe", exe)
    for test in ("studio_windows", *sorted(p.stem for p in WINDOWS.glob("test_*.py"))):
        skip = BY_HAND.get(test) or (asleep() if test in ("test_06", "test_macros06") else None)
        if not skip and "import psutil" in (WINDOWS / f"{test}.py").read_text("utf-8") and not find_spec("psutil"):
            skip = "the Python module psutil is missing"
        step(f"window, {test}", sys.executable, "-X", "utf8", WINDOWS / "hidden_desktop.py", sys.executable, "-X", "utf8",
             WINDOWS / f"{test}.py", exe, skip=skip)


if __name__ == "__main__":
    groups = {"lint": lint, "rust": rust, "lab": lab, "phone": phone, "tools": tools, "windows": windows}
    chosen = sys.argv[1:] or list(groups)
    if set(chosen) - set(groups):
        sys.exit(__doc__)
    for setting in ("PRISME_COOLING_DIR", "PRISME_COOLING_TRIAL"):  # Each build sets its own.
        os.environ.pop(setting, None)
    local = ROOT / ".local/rust/bin"
    if local.is_dir():  # The same toolchain as build.ps1.
        os.environ["PATH"] = str(local) + os.pathsep + os.environ["PATH"]
    for group in chosen:
        print(f"\n{group}", flush=True)
        groups[group]()
    failed = [name for name, code, _ in results if code]
    absent = [f"{name} ({why})" for name, code, why in results if code is None]
    print(f"\n{len(results) - len(failed) - len(absent)} passed, {len(failed)} failed, {len(absent)} not run")
    for title, names in (("Failed", failed), ("Not run", absent)):
        if names:
            print(f"{title}: " + ", ".join(names))
    sys.exit(bool(failed))
