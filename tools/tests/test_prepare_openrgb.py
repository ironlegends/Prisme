"""Offline tests using both official local inputs."""

import hashlib
import json
import os
import sys
import tempfile
import unittest
import zipfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))  # tools/
import prepare_openrgb as prep

LOCAL = Path(__file__).resolve().parents[2] / ".local/openrgb04"
ZIP = LOCAL / "portable.zip"
CAT = LOCAL / "catalog.json"


class Preparation(unittest.TestCase):
    def setUp(self):
        dossier = tempfile.TemporaryDirectory()
        self.addCleanup(dossier.cleanup)
        self.root = Path(dossier.name)
        self.dest = self.root / "portable"

    def test_invalid_archive(self):
        faux = self.root / "faux.zip"
        faux.write_bytes(b"ZIP")
        with self.assertRaisesRegex(ValueError, "SHA-256"):
            prep.preparer(faux, CAT, self.dest)
        self.assertFalse(self.dest.exists())

    def test_modified_catalog(self):
        d = json.loads(CAT.read_bytes())
        noms = d["Detectors"]["detectors"]
        noms["Inconnu"] = noms.pop("AMD Wraith Prism")
        faux = self.root / "catalog.json"
        faux.write_text(json.dumps(d), encoding="utf-8")
        with self.assertRaisesRegex(ValueError, "catalog"):
            prep.preparer(ZIP, faux, self.dest)
        self.assertFalse(self.dest.exists())

    def test_ignores_catalog_preferences_and_profiles(self):
        original = json.loads(CAT.read_bytes())
        original["Server"] = {"default_host": "0.0.0.0", "default_port": 1111}
        original["ProfileManager"] = {
            "open_profile": {"name": "privé", "enabled": True}
        }
        original["Detectors"]["hid_safe_mode"] = False
        catalogue = self.root / "perso.json"
        catalogue.write_text(json.dumps(original), encoding="utf8")
        self.assertEqual(prep.configuration(catalogue), prep.configuration(CAT))

    def test_existing_destination(self):
        self.dest.mkdir()
        with self.assertRaises(FileExistsError):
            prep.preparer(ZIP, CAT, self.dest)
        self.assertEqual(list(self.dest.iterdir()), [])

    def test_linked_parent(self):
        lien = self.root / "alias"
        cible = self.root / "reel"
        cible.mkdir()
        if os.name == "nt":
            import _winapi

            _winapi.CreateJunction(str(cible), str(lien))
            self.addCleanup(lien.rmdir)
        else:
            lien.symlink_to(cible, target_is_directory=True)
        with self.assertRaisesRegex(ValueError, "link"):
            prep.preparer(ZIP, CAT, lien / "portable")
        self.assertFalse((cible / "portable").exists())

    def test_hard_link(self):
        original = self.root / "original.json"
        original.write_bytes(CAT.read_bytes())
        lien = self.root / "alias.json"
        lien.hardlink_to(original)
        with self.assertRaisesRegex(ValueError, "link"):
            prep.preparer(ZIP, lien, self.dest)
        self.assertFalse(self.dest.exists())

    def test_portable(self):
        prep.preparer(ZIP, CAT, self.dest)
        fichier = self.dest / "Prisme.json"
        contenu = fichier.read_bytes()
        self.assertEqual(
            hashlib.sha256(contenu).hexdigest(),
            "6794cae804d92b0ceddf55a5b641b5d14a9dca807d1c0ea49bd088f254f29776",
        )
        noms = json.loads(contenu)["Detectors"]["detectors"]
        self.assertEqual(len(noms), 1924)
        self.assertEqual(
            {k for k, v in noms.items() if v},
            {"Corsair DRAM", "EVGA GeForce RTX 3080 FTW3 Ultra LHR"},
        )
        attendus = {fichier}
        with zipfile.ZipFile(ZIP) as archive:
            for entree in archive.infolist():
                p = (
                    self.dest
                    / "bin"
                    / entree.filename.removeprefix("OpenRGB Windows 64-bit/")
                )
                attendus.add(p)
                if not entree.is_dir():
                    self.assertEqual(p.read_bytes(), archive.read(entree))
        self.assertEqual(set(self.dest.rglob("*")), attendus)


if __name__ == "__main__":
    unittest.main()
