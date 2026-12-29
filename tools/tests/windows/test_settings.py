"""Languages and SignalRGB copies in the Win32 lab. No physical output.

Use --profil-pc only to read the local registry. Prisme saves all files
in a temporary folder. The report contains no profiles.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory

from studio_windows import (
    button, child, choose, click, enabled, exists, find, isolated, process, resize, title,
    wait_for, write,
)
from test_studio import post, status_dialog

LANGUAGES = [
    ("fr", "Français"), ("en", "English"), ("de", "Deutsch"), ("es", "Español"),
    ("it", "Italiano"), ("pt-BR", "Português (Brasil)"), ("pt-PT", "Português (Portugal)"),
    ("nl", "Nederlands"), ("da", "Dansk"), ("sv", "Svenska"), ("pl", "Polski"),
    ("sr", "Српски"), ("ru", "Русский"), ("tr", "Türkçe"), ("ar", "العربية"),
    ("id", "Bahasa Indonesia"), ("ms", "Bahasa Melayu"), ("vi", "Tiếng Việt"),
    ("th", "ไทย"), ("ja", "日本語"), ("ko", "한국어"), ("zh-CN", "简体中文"),
    ("zh-TW", "繁體中文"),
]


def select(h, root, code, label):
    choose(h, 4200, query=label)
    wait_for(lambda: label in title(button(h, 4200)))
    assert (root / "langue.txt").read_text(encoding="utf-8") == code
    assert enabled(button(h, 580))
    return title(button(h, 4201))


def languages(exe):
    with TemporaryDirectory() as td:
        with isolated(exe, td, language=None) as (h, root):
            resize(h, 950, 696)
            click(h, 176)
            assert "English" in title(button(h, 4200))
            assert "Import" in title(button(h, 4201))
            assert not (root / "langue.txt").exists()
            labels = {select(h, root, code, name) for code, name in LANGUAGES}
            assert len(labels) >= 15, len(labels)
            assert not (root / "signalrgb.json").exists()
        with isolated(exe, td, language=None) as (h, root):
            click(h, 176)
            assert LANGUAGES[-1][1] in title(button(h, 4200))
            assert select(h, root, *LANGUAGES[0]) == "Importer"
            assert "Désactivé" in title(button(h, 580))
    print("23 languages selected, settings reloaded at startup, API inactive", flush=True)


def confirm(h, number, yes):
    click(h, number)
    dlg = wait_for(lambda: find("#32770", "Prisme · SignalRGB"))
    assert process(dlg) == process(h)
    assert post(child(dlg, 6 if yes else 7), 0xF5, 0, 0)
    wait_for(lambda: not exists(dlg))


def imports(exe):
    with TemporaryDirectory() as td:
        def query(op):
            out = subprocess.check_output(
                [str(exe.resolve()), op], env=dict(os.environ, LOCALAPPDATA=td),
                timeout=10, creationflags=subprocess.CREATE_NO_WINDOW,
            )
            return json.loads(out)

        target = Path(td) / "Prisme" / "signalrgb.json"
        scan = query("--inspecter-signalrgb")
        assert not target.exists() and not scan["imported"]
        with isolated(exe, td) as (h, _):
            click(h, 176)
            confirm(h, 4201, False)
            assert not target.exists()
            confirm(h, 4201, True)
            wait_for(target.is_file)
            saved = hashlib.sha256(target.read_bytes()).digest()
            resize(h, 950, 696)
            click(h, 4900)
            assert not enabled(button(h, 4905))
            write(h, 4901, "Studio")
            click(h, 4903)
            one = target.parent / "signalrgb-copy-01.json"
            original = wait_for(lambda: one.read_bytes() if one.exists() else None)
            assert "Studio" in title(button(h, 4902))
            write(h, 4901, "STUDIO")
            click(h, 4903)
            assert one.read_bytes() == original
            assert len(list(target.parent.glob("signalrgb-copy-*.json"))) == 1
            write(h, 4901, "Cinéma")
            click(h, 4903)
            two = target.parent / "signalrgb-copy-02.json"
            wait_for(two.is_file)
            assert "Cinéma" in title(button(h, 4902))
            choose(h, 4902, 0)
            click(h, 4906)
            exported = wait_for(lambda: next(target.parent.glob("*.signalrgb.json"), None))
            assert json.loads(exported.read_text(encoding="utf-8")) == json.loads(target.read_bytes())
            confirm(h, 4907, False)
            assert one.read_bytes() == original
            confirm(h, 4905, False)
            assert saved == hashlib.sha256(target.read_bytes()).digest()
            confirm(h, 4905, True)
            wait_for(lambda: enabled(button(h, 4210)))
            resize(h, 1344, 836)
            for n in range(4210, 4214):
                click(h, n)
                assert not enabled(button(h, 4214))
                if enabled(button(h, 4215)):
                    click(h, 4215)
                    assert enabled(button(h, 4214))
                    click(h, 4214)
            if (link := child(h, 4250)) and enabled(link):
                click(h, 4250)
                button(h, 4251)
                if child(h, 4253):
                    choose(h, 4253, 0)
                if child(h, 4252):
                    choose(h, 4252, 0)
                click(h, 176)
                click(h, 4202)
            confirm(h, 4203, False)
            assert saved == hashlib.sha256(target.read_bytes()).digest()
            click(h, 4216)
            assert "Recharger" in title(button(h, 4201))
            assert "—  actif" not in status_dialog(h)
        with isolated(exe, td) as (h, _):
            click(h, 176)
            click(h, 4900)
            assert "Studio" in title(button(h, 4902))
            choose(h, 4902, 1)
            assert "Cinéma" in title(button(h, 4902))
            confirm(h, 4907, True)
            wait_for(lambda: not two.exists())
            assert one.read_bytes() == original
            click(h, 4216)
            click(h, 4202)
            confirm(h, 4203, True)
            wait_for(lambda: not target.exists())
            assert "Importer" in title(button(h, 4201))
            assert one.read_bytes() == original
            print("Named copies, duplicate, export, restore and removal verified", flush=True)
        result = query("--importer-signalrgb")
        assert result["report"] == scan["report"] and result["imported"]
        assert saved == hashlib.sha256(target.read_bytes()).digest()
        assert query("--profil-signalrgb-actif") == {"source": "SignalRGB"}
        assert not target.exists()
    print("Reversible SignalRGB import, details, pagination and restart verified", flush=True)


if __name__ == "__main__":
    args = argparse.ArgumentParser(description=__doc__)
    args.add_argument("exe", type=Path)
    args.add_argument("--profil-pc", action="store_true")
    options = args.parse_args()
    if not __debug__:
        raise RuntimeError("Assertions required.")
    languages(options.exe)
    if options.profil_pc:
        imports(options.exe)
