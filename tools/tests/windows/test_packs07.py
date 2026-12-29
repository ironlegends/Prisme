"""Exercise the local pack workflow with studio-lab and an isolated library."""

import json
import os
import subprocess
import sys
from pathlib import Path

from studio_windows import button, click, enabled, isolated, resize, title


def check(exe):
    with isolated(exe, language="en") as (h, data):

        def cli(*args, success=True):
            result = subprocess.run(
                [str(exe.resolve()), *map(str, args)],
                env=dict(
                    os.environ, LOCALAPPDATA=str(data.parent), PRISME_WIN32_TEST="1"
                ),
                creationflags=subprocess.CREATE_NO_WINDOW,
                capture_output=True,
                check=False,
                timeout=10,
            )
            assert result.returncode == (0 if success else 1), result
            doc = json.loads(result.stdout)
            assert ("error" in doc) != success
            return doc

        source = (
            Path(__file__).resolve().parents[3]
            / "examples/packs/Fjord.prisme-pack.json"
        )
        assert cli("--check-pack", source) == {
            "format": "prisme.pack.v1",
            "effects": 2,
            "layers": 2,
        }
        fresh = data / "single.prisme-pack.json"
        assert cli("--export-pack", source, 2, fresh)["effects"] == 1
        before = fresh.read_bytes()
        assert json.loads(before)["effects"][0]["name"] == "Polar tide"
        cli("--export-pack", source, 1, fresh, success=False)
        assert fresh.read_bytes() == before
        invalid = json.loads(before)
        invalid["effects"][0]["layers"][0]["script"] = "unsupported"
        fresh.write_text(json.dumps(invalid), encoding="utf-8")
        cli("--check-pack", fresh, success=False)

        resize(h, 950, 696)
        click(h, 29)
        library = data / "collections.json"
        original = library.read_bytes() if library.exists() else None
        click(h, 6000)
        assert "Under the ice" in title(button(h, 6010))
        assert not enabled(button(h, 6014)) and not enabled(button(h, 6015))
        click(h, 6003)
        click(h, 6011)
        assert "Silk market" in title(button(h, 6011))
        click(h, 6016)
        click(h, 6017)
        click(h, 6016)
        assert (library.read_bytes() if library.exists() else None) == original
        click(h, 6006)
        after = library.read_bytes()
        saved = json.loads(after)
        assert saved["slots"][0]["name"] == "Silk market"
        assert len(saved["slots"][0]["look"]["layers"]) == 2
        assert saved["excluded"] == [0]
        resize(h, 1344, 836)
        click(h, 6011)
        click(h, 6005)
        assert enabled(button(h, 6008))
        assert library.read_bytes() == after
        click(h, 6001)
        click(h, 6000)
        click(h, 20)
        click(h, 29)
        assert enabled(button(h, 6000))
    print(
        "OK · local pack CLI, selection, isolated save, effect apply and navigation"
    )


if __name__ == "__main__":
    check(Path(sys.argv[1]))
