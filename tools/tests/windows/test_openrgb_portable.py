"""Test the portable server without detection. The studio-lab binary enforces --nodetect."""

import argparse
import json
import shutil
import socket
import sys
import tempfile
from pathlib import Path
from unittest.mock import patch

import psutil
from studio_windows import (
    button,
    click,
    enabled,
    exists,
    find,
    isolated,
    process,
    resize,
    title,
    wait_for,
)
from test_openrgb import ADDRESS
from test_openrgb_ui import verify
from test_studio import no_frames, post, press, refuse

sys.path.insert(0, str(Path(__file__).resolve().parents[2]))  # tools/
from measure_openrgb import visible
from prepare_openrgb import preparer

DIALOG = "Prisme · OpenRGB portable"


def available(port=6742):
    with socket.socket() as s:
        s.setsockopt(socket.SOL_SOCKET, socket.SO_EXCLUSIVEADDRUSE, 1)
        s.bind((ADDRESS[0], port))


def accept(h, control=960):
    wait_for(
        lambda: enabled(button(h, control))
    )  # Process inventory every 750 ms.
    press(h, control)
    dialog = wait_for(lambda: find("#32770", DIALOG))
    assert process(dialog) == process(h)
    assert post(button(dialog, 6), 0xF5, 0, 0)
    wait_for(lambda: not exists(dialog))


def assert_local(proc, port):
    assert not visible(proc.pid) and not proc.children()
    assert "--nodetect" in proc.cmdline() and "--noautoconnect" in proc.cmdline()
    assert [c.laddr for c in proc.net_connections() if c.status == "LISTEN"] == [
        ("127.0.0.1", port)
    ]
    args = proc.cmdline()
    config = Path(args[args.index("--config") + 1]) / "OpenRGB.json"
    detectors = json.loads(config.read_bytes())["Detectors"]["detectors"]
    return {name for name, on in detectors.items() if on}


def exercise(h):
    app = psutil.Process(process(h))
    resize(h, 950, 696)
    click(h, 23)
    assert enabled(button(h, 960)) and not app.children()
    refuse(h, 960, DIALOG)
    available()
    assert not app.children()
    print("Refusal honored, no process started", flush=True)
    click(h, 962)
    for key in (964, 963):
        click(h, key)
    for closing in (False, True):
        if closing:
            for key in (963, 965, 966):
                wait_for(lambda key=key: enabled(button(h, key)))
                click(h, key)
        accept(h)
        try:
            wait_for(lambda: "Aucune cible" in title(button(h, 959)))
        except TimeoutError as exc:
            raise RuntimeError(
                (title(button(h, 959)), title(button(h, 960)), app.children())
            ) from exc
        (server,) = app.children()
        names = assert_local(server, ADDRESS[1])
        assert not enabled(button(h, 964))
        assert not {
            "ASRock Polychrome USB", "Razer Chroma Addressable RGB Controller",
            "SteelSeries Rival 5", "SteelSeries Apex 7", "SteelSeries Apex Pro",
            "Corsair iCUE Link System Hub", "Govee"
        } & names
        assert len(names) == (252 if closing else 3)
        assert {"Razer Blackwidow V4 X", "Razer Goliathus Extended",
                "Razer Base Station Chroma"} <= names
        assert "Arrêter" in title(button(h, 960))
        assert not enabled(button(h, 86))
        verify(h, "Aucune cible")
        assert no_frames(h)
        if closing:
            return server.pid
        wait_for(lambda: enabled(button(h, 960)))
        click(h, 960)
        wait_for(lambda pid=server.pid: not psutil.pid_exists(pid))
        wait_for(lambda: "Lancer" in title(button(h, 960)))
        available()
        print("Start, recheck and stop from Devices", flush=True)


def startup(lab, root, kit, archive, catalogue):
    state = root / "Prisme" / "openrgb-start-lab.bin"
    with isolated(lab, root) as (h, _):
        click(h, 23)
        click(h, 962)
        assert "Démarrer OpenRGB automatiquement" in title(button(h, 967))
        refuse(h, 967, DIALOG)
        assert not state.exists()
        click(h, 964)
        click(h, 963)
        accept(h, 967)
        wait_for(lambda: state.is_file() and state.stat().st_size)
        assert not psutil.Process(process(h)).children()
    with socket.socket() as other:
        other.bind(ADDRESS)
        other.listen()
        with isolated(lab, root) as (h, _):
            click(h, 23)
            wait_for(lambda: "incompatible" in title(button(h, 959)))
            assert not psutil.Process(process(h)).children() and state.read_bytes()
    for revoke in (False, True):
        with isolated(lab, root) as (h, _):
            click(h, 23)
            click(h, 962)
            wait_for(lambda: "Aucune cible" in title(button(h, 959)))
            assert not find("#32770", DIALOG) and not enabled(button(h, 86))
            (server,) = psutil.Process(process(h)).children()
            assert len(assert_local(server, ADDRESS[1])) == 3
            if revoke:
                click(h, 967)
                accept(h, 967)
                click(h, 967)
                assert server.is_running()
        wait_for(lambda: not server.is_running())
        available()
    with isolated(lab, root) as (h, _):
        click(h, 23)
        click(h, 962)
        assert not psutil.Process(process(h)).children()
        accept(h, 967)
        refuse(h, 964, DIALOG)
        assert not state.read_bytes()
        accept(h, 967)

    moved = root / "relocated"
    moved.mkdir()
    preparer(archive, catalogue, moved / kit.name)
    shutil.copyfile(lab, moved / lab.name)
    with isolated(moved / lab.name, root) as (h, _):
        dialog = wait_for(lambda: find("#32770", DIALOG))
        assert process(dialog) == process(h) and not state.read_bytes()
        assert post(button(dialog, 7), 0xF5, 0, 0)
        wait_for(lambda: not exists(dialog))
        assert not psutil.Process(process(h)).children()
    with isolated(lab, root) as (h, _):
        click(h, 23)
        click(h, 962)
        accept(h, 967)
    config = kit / "Prisme.json"
    original = config.read_bytes()
    config.write_bytes(original.replace(b'"Corsair DRAM":true', b'"Corsair DRAM":null'))
    with isolated(lab, root) as (h, _):
        wait_for(lambda: not state.read_bytes())
        assert not psutil.Process(process(h)).children()
        available()
    config.write_bytes(original)
    print("Opt-in, two silent starts, revocation, scope and integrity checks passed", flush=True)


def check(exe, archive, catalogue):
    if not __debug__:
        raise RuntimeError("Lab assertions must remain enabled.")
    if "PrismeLabIsolated".encode("utf-16-le") not in exe.read_bytes():
        raise RuntimeError("Build with --features studio-lab.")
    available()
    with tempfile.TemporaryDirectory() as temp:
        root = Path(temp)
        lab = root / "prisme.exe"
        kit = root / "OpenRGB-1.1-x64"
        preparer(archive, catalogue, kit)
        shutil.copyfile(exe, lab)
        sentinel = root / "Profil Windows témoin"
        sentinel.mkdir()
        with patch.dict("os.environ", APPDATA=str(sentinel)), isolated(lab) as (h, _):
            pid = exercise(h)
        assert not (sentinel / "OpenRGB").exists(), (
            "The server accessed the global profile"
        )
        wait_for(lambda: not psutil.pid_exists(pid))
        available()
        print("Server closed with Prisme, port 6742 released", flush=True)

        startup(lab, root, kit, archive, catalogue)

        with isolated(lab) as (h, _):
            click(h, 23)
            app = psutil.Process(process(h))
            config = kit / "Prisme.json"
            config.write_bytes(
                config.read_bytes().replace(
                    b'"Corsair DRAM":true', b'"Corsair DRAM":null'
                )
            )
            accept(h)
            wait_for(lambda: "incompatible" in title(button(h, 959)))
            assert not app.children()
            available()
        print("Server rejected with modified filter", flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("exe", type=Path)
    parser.add_argument("archive", type=Path)
    parser.add_argument("catalogue", type=Path)
    args = parser.parse_args()
    check(args.exe, args.archive, args.catalogue)
