"""Prepare OpenRGB 1.1 for Windows x64 offline without running the ZIP contents.

Usage: python tools/prepare_openrgb.py OpenRGB.zip catalogue.json OpenRGB-1.1-x64
Creates only the destination directory, which must not already exist.
"""

import argparse
import hashlib
import io
import json
import shutil
import stat
import zipfile
from pathlib import Path

URL = "https://codeberg.org/OpenRGB/OpenRGB/releases/download/release_1.1/OpenRGB_1.1_Windows_64_8e16de2.zip"
SHA256 = "63291726c6fc84eb479ef2ee752e97e1187f6ce9c49fd27eee40ded588a8172a"
FILTRE_SHA256 = "6794cae804d92b0ceddf55a5b641b5d14a9dca807d1c0ea49bd088f254f29776"
ACTIFS = {"Corsair DRAM", "EVGA GeForce RTX 3080 FTW3 Ultra LHR"}
PREFIXE = "OpenRGB Windows 64-bit/"


def verifier_chemin(chemin):
    chemin = chemin.absolute()
    for p in (*reversed(chemin.parents), chemin):
        try:
            info = p.lstat()
        except FileNotFoundError:
            continue
        if (
            stat.S_ISLNK(info.st_mode)
            or getattr(info, "st_file_attributes", 0)
            & stat.FILE_ATTRIBUTE_REPARSE_POINT
        ):
            raise ValueError(f"Path contains a forbidden link: {p}")
        if stat.S_ISREG(info.st_mode) and info.st_nlink > 1:
            raise ValueError(f"Hard-linked file not allowed: {p}")


def configuration(catalogue):
    d = json.loads(catalogue.read_bytes())
    try:
        section = d["Detectors"]
        noms = section["detectors"]
    except (KeyError, TypeError) as exc:
        raise ValueError("Incompatible catalog structure") from exc
    if not isinstance(noms, dict) or not all(
        isinstance(v, bool) for v in noms.values()
    ):
        raise ValueError("Incompatible catalog values")
    # Use only names from the catalog. Never copy private settings.
    # Prepopulate ProfileManager entries so version 1.1 does not
    # rewrite the verified file before the server starts.
    d = {
        "Detectors": {
            "detectors": {k: k in ACTIFS for k in noms},
            "hid_safe_mode": True,
            "initial_detection_delay_ms": 0,
        },
        "Server": {
            "all_controllers": False,
            "default_host": "127.0.0.1",
            "default_port": 6742,
            "legacy_workaround": False,
        },
        "ProfileManager": {
            f"{when}_profile": {"enabled": False, "name": ""}
            for when in (
                "open",
                "exit",
                "resume",
                "suspend",
                "service_shutdown",
                "service_startup",
            )
        },
    }
    contenu = json.dumps(
        d, ensure_ascii=False, sort_keys=True, separators=(",", ":")
    ).encode("utf-8")
    if hashlib.sha256(contenu).hexdigest() != FILTRE_SHA256:
        raise ValueError("Filter hash mismatch, incompatible catalog")
    return contenu


def preparer(archive, catalogue, destination):
    for p in (archive, catalogue, destination):
        verifier_chemin(p)
    if destination.exists():
        raise FileExistsError(f"Destination already exists: {destination}")
    donnees = archive.read_bytes()
    if hashlib.sha256(donnees).hexdigest() != SHA256:
        raise ValueError("OpenRGB ZIP SHA-256 mismatch")
    filtre = configuration(catalogue)
    # Extract only verified bytes without reopening the path.
    with zipfile.ZipFile(io.BytesIO(donnees)) as z:
        destination.mkdir()
        try:
            for entree in z.infolist():
                cible = destination / "bin" / entree.filename.removeprefix(PREFIXE)
                if entree.is_dir():
                    cible.mkdir(parents=True, exist_ok=True)
                else:
                    cible.parent.mkdir(parents=True, exist_ok=True)
                    with z.open(entree) as source, cible.open("xb") as sortie:
                        shutil.copyfileobj(source, sortie)
            with (destination / "Prisme.json").open("xb") as sortie:
                sortie.write(filtre)
        except BaseException:
            shutil.rmtree(destination)
            raise


def main():
    parser = argparse.ArgumentParser(
        description=__doc__, epilog=f"Official ZIP: {URL}"
    )
    parser.add_argument("archive", type=Path)
    parser.add_argument("catalogue", type=Path)
    parser.add_argument(
        "destination", type=Path, help="New folder in an existing directory"
    )
    args = parser.parse_args()
    try:
        preparer(args.archive, args.catalogue, args.destination)
    except (ValueError, OSError, zipfile.BadZipFile) as exc:
        parser.error(str(exc))


if __name__ == "__main__":
    main()
