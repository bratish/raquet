"""Portable Debian payload checks; real dpkg/install checks run on Linux."""

import gzip
import hashlib
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "scripts"))
import package_deb as DEB
from test_release_tools import PACKAGING, linux_elf, linux_sections, write_package_inputs


class DebianPackageTests(unittest.TestCase):
    def setUp(self):
        self.temporary = tempfile.TemporaryDirectory()
        self.addCleanup(self.temporary.cleanup)
        self.root = Path(self.temporary.name).resolve()
        write_package_inputs(self.root)
        (self.root / "docs").mkdir()
        (self.root / "docs/raquet.1").write_text('.TH RAQUET 1\n')
        self.binary = self.root / "binary"
        self.binary.write_bytes(linux_elf())
        self.output = self.root / "output"
        self.epoch = 1794208205

    def build(self, revision="1", epoch=1794208205):
        return DEB.make_deb(self.root, self.binary, self.output, revision, epoch)

    def test_metadata_payload_and_no_user_paths_or_scripts(self):
        version, control, files = DEB.package_files(self.root, linux_elf(), "1", self.epoch)
        self.assertEqual(version, "0.2.0")
        for line in ("Package: raquet", "Version: 0.2.0-1", "Architecture: amd64",
                     "Depends: ca-certificates", "Homepage: https://raquet.in"):
            self.assertIn(line + "\n", control)
        self.assertNotIn("libc6", control)
        self.assertNotIn("openssl", control)
        self.assertEqual(set(files), {
            "usr/bin/raquet", "usr/share/man/man1/raquet.1.gz",
            DEB.DOC_DIR + "/changelog.Debian.gz",
            *(DEB.DOC_DIR + "/" + ("copyright" if name == "LICENSE" else name)
              for name in PACKAGING.DOCUMENTS),
        })
        for name in PACKAGING.DOCUMENTS:
            destination = "copyright" if name == "LICENSE" else name
            self.assertEqual(files[DEB.DOC_DIR + "/" + destination], (self.root / name).read_bytes())
        self.assertEqual(gzip.decompress(files["usr/share/man/man1/raquet.1.gz"]), b'.TH RAQUET 1\n')

    def test_missing_or_changed_mpl_source_blocks_debian_output(self):
        path = self.root / PACKAGING.SOURCE_DIR / "src/lib.rs"
        path.unlink()
        with self.assertRaisesRegex(ValueError, "Missing regular"):
            self.build()
        self.assertFalse(self.output.exists())
        path.write_text("not the original source")
        with self.assertRaisesRegex(ValueError, "checksum mismatch"):
            self.build()
        self.assertFalse(self.output.exists())

    def test_payload_is_repeatable_and_revision_orders_upgrades(self):
        first = DEB.package_files(self.root, linux_elf(), "1", self.epoch)
        self.assertEqual(first, DEB.package_files(self.root, linux_elf(), "1", self.epoch))
        _, control, files = DEB.package_files(self.root, linux_elf(), "2", self.epoch)
        self.assertIn("Version: 0.2.0-2\n", control)
        self.assertEqual(files["usr/bin/raquet"], first[2]["usr/bin/raquet"])
        self.assertIn(b"0.2.0-2", gzip.decompress(files[DEB.DOC_DIR + "/changelog.Debian.gz"]))

    def test_native_notice_omission_or_drift_blocks_debian(self):
        path = self.root / PACKAGING.NOTICE_DIR / "aws-lc-sys/fiat-LICENSE"
        original = path.read_bytes()
        path.unlink()
        with self.assertRaisesRegex(ValueError, "Missing regular"):
            self.build()
        path.write_bytes(original + b"\n")
        with self.assertRaisesRegex(ValueError, "checksum mismatch"):
            self.build()
        self.assertFalse(self.output.exists())

    def test_distribution_notice_omission_blocks_debian(self):
        (self.root / PACKAGING.DISTRIBUTION_NOTICES / "NOTICES.txt").unlink()
        with self.assertRaisesRegex(ValueError, "Missing regular"):
            self.build()
        self.assertFalse(self.output.exists())

    def test_rejects_bad_revision_epoch_and_dynamic_binary(self):
        for revision in ("0", "01", "1\nDepends: unsafe", "1-2", "../1", ""):
            with self.subTest(revision=revision), self.assertRaises(ValueError):
                self.build(revision=revision)
        for epoch in (-1, 2**31, "today"):
            with self.subTest(epoch=epoch), self.assertRaises(ValueError):
                self.build(epoch=epoch)
        self.binary.write_bytes(linux_elf([(3, b"ld.so\0")]))
        with patch.object(DEB.subprocess, "check_output") as execute:
            with self.assertRaises(ValueError):
                self.build()
            execute.assert_not_called()
        self.assertFalse(self.output.exists())

    def test_requires_source_timestamp(self):
        with patch.dict(os.environ, {}, clear=True), self.assertRaises(ValueError):
            self.build(epoch=None)
        self.assertFalse(self.output.exists())

    def test_rejects_unstripped_binary_before_execution(self):
        self.binary.write_bytes(linux_sections([0, 2]))
        with patch.object(DEB.subprocess, "check_output") as execute:
            with self.assertRaisesRegex(ValueError, "symbol-stripped"):
                self.build()
            execute.assert_not_called()
        self.assertFalse(self.output.exists())

    def test_missing_or_symlinked_inputs_are_rejected(self):
        (self.root / "README.md").unlink()
        with self.assertRaises(ValueError):
            self.build()
        (self.root / "README.md").symlink_to(self.root / "LICENSE")
        with self.assertRaises(ValueError):
            self.build()
        self.binary.unlink()
        self.binary.symlink_to(self.root / "LICENSE")
        with self.assertRaises(ValueError):
            self.build()

    def test_existing_and_symlinked_output_are_rejected(self):
        self.output.mkdir()
        with self.assertRaises(ValueError):
            self.build()
        link = self.root / "link"
        link.symlink_to(self.output, target_is_directory=True)
        with self.assertRaises(ValueError):
            DEB.make_deb(self.root, self.binary, link / "new", epoch=self.epoch)

    def test_symlinked_document_directory_is_rejected(self):
        (self.root / "docs").rename(self.root / "real-docs")
        (self.root / "docs").symlink_to(self.root / "real-docs", target_is_directory=True)
        with self.assertRaises(ValueError):
            self.build()

    def test_missing_dpkg_does_not_create_output(self):
        with patch.object(DEB.shutil, "which", return_value=None), self.assertRaises(ValueError):
            self.build()
        self.assertFalse(self.output.exists())

    def test_wrong_binary_version_does_not_create_output(self):
        with patch.object(DEB.shutil, "which", return_value="dpkg-deb"), \
                patch.object(DEB.subprocess, "check_output", return_value="raquet 0.1.0\n"), \
                self.assertRaises(ValueError):
            self.build()
        self.assertFalse(self.output.exists())

    def test_staging_modes_metadata_checksum_and_build_failure(self):
        def build(command, **kwargs):
            stage = Path(command[-2])
            self.assertIn("--root-owner-group", command)
            self.assertNotIn("--nocheck", command)
            self.assertEqual(kwargs["env"]["SOURCE_DATE_EPOCH"], str(self.epoch))
            self.assertEqual({p.name for p in (stage / "DEBIAN").iterdir()}, {"control", "md5sums"})
            for path in stage.rglob("*"):
                self.assertEqual(int(path.stat().st_mtime), self.epoch)
                expected = 0o755 if path.is_dir() or path == stage / "usr/bin/raquet" else 0o644
                self.assertEqual(path.stat().st_mode & 0o777, expected)
            for line in (stage / "DEBIAN/md5sums").read_text().splitlines():
                digest, name = line.split("  ", 1)
                self.assertEqual(digest, hashlib.md5((stage / name).read_bytes()).hexdigest())
            Path(command[-1]).write_bytes(b"synthetic deb output")

        with patch.object(DEB.shutil, "which", return_value="dpkg-deb"), \
                patch.object(DEB.subprocess, "check_output", return_value="raquet 0.2.0\n"), \
                patch.object(DEB.subprocess, "run", side_effect=build):
            result = self.build()
        self.assertEqual(result.name, "raquet_0.2.0-1_amd64.deb")
        self.assertEqual((self.output / "SHA256SUMS").read_text(),
                         hashlib.sha256(result.read_bytes()).hexdigest() + "  " + result.name + "\n")

        self.output = self.root / "failed-output"
        with patch.object(DEB.shutil, "which", return_value="dpkg-deb"), \
                patch.object(DEB.subprocess, "check_output", return_value="raquet 0.2.0\n"), \
                patch.object(DEB.subprocess, "run", side_effect=subprocess.CalledProcessError(2, "dpkg-deb")), \
                self.assertRaises(subprocess.CalledProcessError):
            self.build()
        self.assertFalse(self.output.exists())


if __name__ == "__main__":
    unittest.main()
