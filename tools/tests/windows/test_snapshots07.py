"""Local snapshot UI and CLI in the isolated Win32 lab. No live profile needed."""

import argparse
import json
import os
import subprocess
from pathlib import Path
from tempfile import TemporaryDirectory

from studio_windows import (
    button,
    child,
    click,
    enabled,
    exists,
    find,
    isolated,
    post,
    process,
    resize,
    title,
    wait_for,
)


def confirm_remove(h, yes):
    click(h, 4926)
    dlg = wait_for(lambda: find("#32770", "Snapshots"))
    assert process(dlg) == process(h)
    assert post(child(dlg, 6 if yes else 7), 0xF5, 0, 0)
    wait_for(lambda: not exists(dlg))


def exercise(exe):
    with TemporaryDirectory(prefix="PrismeSnapshots-") as td:
        root = Path(td) / "Prisme"
        root.mkdir()
        language = root / "langue.txt"
        favorites = root / "favoris.json"
        macros = root / "macros.json"
        first = root / "snapshot-01.dpapi"
        language.write_bytes(b"en")
        favorites.write_bytes(b"[1,2]")
        macros.write_bytes(
            b'[{"rules":[{"trigger":"Clock","value":"22:12","action":"Next","enabled":true}]}]'
        )
        (root / "collections.json").write_bytes(
            b'{"version":1,"slots":[{"name":"PrivateBoard","look":{}},null,null]}'
        )
        (root / "plans.json").write_bytes(b'{"version":1,"plans":[]}')
        (root / "favoris-signalrgb.json").write_bytes(b"[]")
        canary = root / "ignored.ini"
        canary.write_bytes(b"unrelated")

        def cli(*args, success=True):
            p = subprocess.run(
                [str(exe.resolve()), *args],
                env=dict(os.environ, LOCALAPPDATA=td, PRISME_WIN32_TEST="1"),
                timeout=20,
                capture_output=True,
                creationflags=subprocess.CREATE_NO_WINDOW,
                check=False,
            )
            assert p.returncode == (0 if success else 1), (args[0], p.returncode)
            for value in [b"PrivateBoard", b"unrelated", b"22:12", b"stamp"]:
                assert value not in p.stdout
            result = json.loads(p.stdout)
            assert ("error" in result) != success
            return result

        with isolated(exe, td, language=None) as (h, _):
            resize(h, 950, 696)
            click(h, 176)
            assert "Snapshots" in title(button(h, 4920))
            click(h, 4920)
            assert not enabled(button(h, 4922))
            click(h, 4921)
            wait_for(lambda: enabled(button(h, 4926)))
            assert first.is_file() and b"PrivateBoard" not in first.read_bytes()
            assert "01" in title(button(h, 4922))
            assert enabled(button(h, 4925))
            click(h, 4925)
            assert enabled(button(h, 4924)) and not enabled(button(h, 4925))
            click(h, 4924)
            data = first.read_bytes()
            confirm_remove(h, False)
            assert first.read_bytes() == data
            confirm_remove(h, True)
            wait_for(lambda: enabled(button(h, 4927)))
            assert not first.exists()
            assert len(list((root / "snapshot-trash").glob("*.dpapi"))) == 1
            click(h, 4927)
            wait_for(lambda: enabled(button(h, 4926)))
            assert first.read_bytes() == data
            resize(h, 1344, 836)
            click(h, 4923)
            review = cli("--inspect-snapshot", "1")
            assert review["files"] >= 6
            busy = cli(
                "--restore-snapshot", "1", "--confirm", review["code"], success=False
            )
            assert "Close Prisme" in busy["error"]
            click(h, 4216)
            assert "Off" in title(button(h, 580))

        assert len(cli("--list-snapshots")["snapshots"]) == 1
        language.write_bytes(b"fr")
        stale = cli("--inspect-snapshot", "1")
        favorites.write_bytes(b"[3]")
        cli("--restore-snapshot", "1", "--confirm", stale["code"], success=False)
        assert language.read_bytes() == b"fr" and favorites.read_bytes() == b"[3]"
        checked = cli("--inspect-snapshot", "1")
        assert checked["changes"] >= 3
        result = cli("--restore-snapshot", "1", "--confirm", checked["code"])
        assert result["previous"] == 2 and result["restored"] == checked["changes"]
        assert language.read_bytes() == b"en" and favorites.read_bytes() == b"[1,2]"
        assert json.loads(macros.read_bytes())[0]["rules"][0]["enabled"] is False
        assert cli("--inspect-snapshot", "1")["changes"] == 0
        assert cli("--create-snapshot")["slot"] == 3
        assert canary.read_bytes() == b"unrelated"
        assert len(cli("--list-snapshots")["snapshots"]) == 3
    print("Snapshots, recovery from trash, offline restore and stale preview checked.")


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("Assertions required.")
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("exe", type=Path)
    exercise(parser.parse_args().exe)
