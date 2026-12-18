"""Portable packaging checks; no downloads, installs, or application data."""

import importlib.util
from pathlib import Path
import struct
import tempfile
import unittest
from unittest.mock import patch
import tarfile
import hashlib
import json
import os
import subprocess
import sys

SPEC = importlib.util.spec_from_file_location("packaging", Path(__file__).resolve().parents[1] / "scripts/package_release.py")
PACKAGING = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(PACKAGING)

PROBE_SPEC = importlib.util.spec_from_file_location(
    "linux_toolchain", PACKAGING.ROOT / "scripts/check_linux_toolchain.py")
PROBE = importlib.util.module_from_spec(PROBE_SPEC)
with patch.dict(sys.modules, {"package_release": PACKAGING}):
    PROBE_SPEC.loader.exec_module(PROBE)


def write_package_inputs(root):
    """Copy only reviewed packaging inputs, including the real locked source."""
    (root / "Cargo.toml").write_text('[package]\nversion = "0.2.0"\n')
    for name in (*PACKAGING.DOCUMENTS, "Cargo.lock"):
        path = root / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes((PACKAGING.ROOT / name).read_bytes())


def linux_elf(extra_segments=(), kind=3):
    """Small structural ELF fixtures; never executed by a test."""
    count = 1 + len(extra_segments)
    data = bytearray(64 + count * 56)
    data[:7] = b"\x7fELF\x02\x01\x01"
    struct.pack_into("<HHI", data, 16, kind, 62, 1)
    struct.pack_into("<Q", data, 32, 64)
    struct.pack_into("<HHH", data, 52, 64, 56, count)
    struct.pack_into("<IIQQQQQQ", data, 64, 1, 5, 0, 0, 0, len(data), len(data), 4096)
    for index, (segment_kind, body) in enumerate(extra_segments, 1):
        struct.pack_into("<IIQQQQQQ", data, 64 + index * 56,
                         segment_kind, 4, len(data), 0, 0, len(body), len(body), 8)
        data.extend(body)
    return bytes(data)


def linux_sections(kinds):
    data = bytearray(linux_elf())
    struct.pack_into("<Q", data, 40, len(data))
    struct.pack_into("<HH", data, 58, 64, len(kinds))
    for kind in kinds:
        section = bytearray(64)
        struct.pack_into("<I", section, 4, kind)
        data.extend(section)
    return bytes(data)


class LinuxToolchainTests(unittest.TestCase):
    def run_probe(self, binary, output="raquet-musl-probe\n", failure=None):
        calls = []

        def run(command, **kwargs):
            calls.append(command)
            if "--target" in command:
                Path(command[command.index("-o") + 1]).write_bytes(binary)
            elif failure:
                raise failure
            return subprocess.CompletedProcess(command, 0, stdout=output)

        self.calls = calls
        with patch.object(PROBE.platform, "system", return_value="Linux"), \
                patch.object(PROBE.platform, "machine", return_value="x86_64"), \
                patch.object(PROBE.subprocess, "run", side_effect=run):
            return PROBE.check_toolchain()

    def test_uses_selected_linker_and_cleans_up_probe(self):
        with patch.dict(os.environ, {"CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_LINKER": "cc"}):
            self.assertEqual(self.run_probe(linux_elf()), "cc")
        self.assertIn("linker=cc", self.calls[0])
        self.assertEqual(len(self.calls), 2)
        self.assertFalse(Path(self.calls[1][0]).exists())

    def test_rejects_dynamic_interpreter_before_execution(self):
        with self.assertRaisesRegex(ValueError, "dynamic interpreter"):
            self.run_probe(linux_elf([(3, b"/lib/ld-musl-x86_64.so.1\0")]))
        self.assertEqual(len(self.calls), 1)

    def test_propagates_startup_failure(self):
        with self.assertRaises(subprocess.CalledProcessError):
            self.run_probe(linux_elf(), failure=subprocess.CalledProcessError(-11, "probe"))

    def test_rejects_unexpected_startup_output(self):
        with self.assertRaisesRegex(ValueError, "Unexpected output"):
            self.run_probe(linux_elf(), output="")

    def test_rejects_wrong_host_without_compilation(self):
        with patch.object(PROBE.platform, "system", return_value="Darwin"), \
                patch.object(PROBE.subprocess, "run") as run:
            with self.assertRaisesRegex(ValueError, "native x86_64 Linux"):
                PROBE.check_toolchain()
            run.assert_not_called()


class ReleaseArchiveTests(unittest.TestCase):
    def test_binary_target_checks(self):
        PACKAGING.validate_binary(b"\xcf\xfa\xed\xfe" + struct.pack("<I", 0x100000C), "aarch64-apple-darwin")
        for target in PACKAGING.TARGETS:
            with self.assertRaises(ValueError):
                PACKAGING.validate_binary(b"not a release executable", target)

    def test_accepts_static_linux_and_static_pie(self):
        for binary in (linux_elf(kind=2), linux_elf(),
                       linux_elf([(2, struct.pack("<qQqQ", 5, 0, 0, 0))])):
            PACKAGING.validate_binary(binary, "x86_64-unknown-linux-musl")

    def test_rejects_linux_dynamic_interpreter_and_libraries(self):
        cases = (linux_elf([(3, b"/lib64/ld-linux-x86-64.so.2\0")]),
                 linux_elf([(2, struct.pack("<qQqQ", 1, 0, 0, 0))]))
        for binary in cases:
            with self.assertRaises(ValueError):
                PACKAGING.validate_binary(binary, "x86_64-unknown-linux-musl")

    def test_rejects_malformed_linux_elf(self):
        valid = linux_elf()
        cases = [valid[:20], valid[:63], valid[:-1],
                 linux_elf([(2, b"short")]), linux_elf([(2, struct.pack("<qQ", 5, 0))]),
                 linux_elf(kind=1)]
        for offset, value in ((4, 1), (5, 2), (6, 2), (18, 183), (54, 0), (56, 0)):
            changed = bytearray(valid)
            changed[offset] = value
            cases.append(bytes(changed))
        for binary in cases:
            with self.subTest(binary=binary[:64]):
                with self.assertRaises(ValueError):
                    PACKAGING.validate_binary(binary, "x86_64-unknown-linux-musl")

    def test_old_gnu_target_is_not_a_static_release_label(self):
        with self.assertRaises(ValueError):
            PACKAGING.validate_binary(linux_elf(), "x86_64-unknown-linux-gnu")

    def test_release_requires_stripped_symbols_but_allows_runtime_symbols(self):
        PACKAGING.validate_binary(linux_sections([0, 11]), "x86_64-unknown-linux-musl")
        with self.assertRaisesRegex(ValueError, "symbol-stripped"):
            PACKAGING.validate_binary(linux_sections([0, 2]), "x86_64-unknown-linux-musl")

    def test_rejects_invalid_section_tables(self):
        valid = linux_sections([0])
        cases = [valid[:-1]]
        for offset, value in ((40, 1), (58, 1), (60, 0)):
            data = bytearray(valid)
            data[offset] = value
            cases.append(bytes(data))
        for data in cases:
            with self.assertRaisesRegex(ValueError, "section header"):
                PACKAGING.validate_binary(data, "x86_64-unknown-linux-musl")

    def test_release_profile_strips_without_changing_development_profile(self):
        manifest = (Path(__file__).resolve().parents[1] / "Cargo.toml").read_text()
        self.assertIn('[profile.release]\nstrip = "symbols"', manifest)
        self.assertNotIn('[profile.dev]', manifest)

    def test_dynamic_linux_binary_cannot_create_archive(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            (root / "Cargo.toml").write_text('[package]\nversion = "0.2.0"\n')
            binary = root / "binary"
            binary.write_bytes(linux_elf([(3, b"ld.so\0")]))
            output = root / "archive"
            with patch.object(PACKAGING.subprocess, "check_output") as run:
                with self.assertRaises(ValueError):
                    PACKAGING.make_archive(root, binary, "x86_64-unknown-linux-musl", output)
                run.assert_not_called()
            self.assertFalse(output.exists())

    def test_archive_contents_permissions_checksum_and_no_overwrite(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary).resolve()
            write_package_inputs(root)
            binary = root / "binary"
            binary.write_bytes(b"\xcf\xfa\xed\xfe" + struct.pack("<I", 0x100000C))
            output = root / "archive"
            with patch.object(PACKAGING.subprocess, "check_output", return_value="raquet 0.2.0\n"):
                archive = PACKAGING.make_archive(root, binary, "aarch64-apple-darwin", output)
                with self.assertRaises(ValueError):
                    PACKAGING.make_archive(root, binary, "aarch64-apple-darwin", output)
            with tarfile.open(archive) as tar:
                members = tar.getmembers()
                self.assertEqual({item.name.split("/", 1)[1] for item in members},
                                 {"raquet", "BUILD.txt", *PACKAGING.DOCUMENTS})
                for item in members:
                    self.assertTrue(item.isfile())
                    self.assertEqual((item.uid, item.gid, item.uname, item.gname), (0, 0, "", ""))
                    self.assertEqual(item.mode, 0o755 if item.name.endswith("/raquet") else 0o644)
                    name = item.name.split("/", 1)[1]
                    if name in PACKAGING.DOCUMENTS:
                        self.assertEqual(tar.extractfile(item).read(), (root / name).read_bytes())
            self.assertTrue((output / "SHA256SUMS").read_text().startswith(hashlib.sha256(archive.read_bytes()).hexdigest()))
            with patch.object(PACKAGING.subprocess, "check_output", return_value="raquet 0.2.0\n"):
                repeat = PACKAGING.make_archive(root, binary, "aarch64-apple-darwin", root / "repeat")
            self.assertEqual(archive.read_bytes(), repeat.read_bytes())

    def test_wrong_binary_version_does_not_create_output(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary).resolve()
            (root / "Cargo.toml").write_text('[package]\nversion = "0.2.0"\n')
            binary = root / "binary"
            binary.write_bytes(b"\xcf\xfa\xed\xfe" + struct.pack("<I", 0x100000C))
            output = root / "archive"
            with patch.object(PACKAGING.subprocess, "check_output", return_value="raquet 0.1.0\n"):
                with self.assertRaises(ValueError):
                    PACKAGING.make_archive(root, binary, "aarch64-apple-darwin", output)
            self.assertFalse(output.exists())


class BundledSourceTests(unittest.TestCase):
    def setUp(self):
        self.temporary = tempfile.TemporaryDirectory()
        self.addCleanup(self.temporary.cleanup)
        self.root = Path(self.temporary.name).resolve()
        write_package_inputs(self.root)

    def test_repository_payload_contains_source_licence_manifest_and_directions(self):
        files = PACKAGING.document_files(PACKAGING.ROOT)
        self.assertTrue({"third-party/README.md", "third-party/option-ext-source.json",
                         *("third-party/option-ext-0.2.0/" + name for name in
                           ("Cargo.toml.orig", "LICENSE.txt", "README.md", "src/lib.rs", "src/impl.rs"))}
                        <= files.keys())
        self.assertIn(b"Mozilla Public License Version 2.0", files[PACKAGING.SOURCE_DIR + "/LICENSE.txt"])
        self.assertIn(b"cargo test --offline", files["third-party/README.md"])

    def test_each_missing_document_is_rejected(self):
        for name in PACKAGING.DOCUMENTS:
            path = self.root / name
            original = path.read_bytes()
            path.unlink()
            with self.subTest(name=name), self.assertRaisesRegex(ValueError, "Missing regular"):
                PACKAGING.document_files(self.root)
            path.write_bytes(original)

    def test_each_changed_original_is_rejected(self):
        for name in PACKAGING.SOURCE_FILES:
            path = self.root / PACKAGING.SOURCE_DIR / name
            original = path.read_bytes()
            path.write_bytes(original + b"\n")
            with self.subTest(name=name), self.assertRaisesRegex(ValueError, "checksum mismatch"):
                PACKAGING.document_files(self.root)
            path.write_bytes(original)

    def test_changed_lock_version_checksum_origin_missing_or_duplicate_dependency_is_rejected(self):
        path = self.root / "Cargo.lock"
        original = path.read_text()
        start = original.index('name = "option-ext"')
        end = original.index("[[package]]", start)
        entry = original[start:end]
        cases = [entry.replace('"0.2.0"', '"0.3.0"'),
                 entry.replace('checksum = "', 'checksum = "0'),
                 entry.replace("crates.io-index", "another-index"),
                 entry.replace('"option-ext"', '"removed"'),
                 entry + "[[package]]\n" + entry]
        for changed in cases:
            path.write_text(original[:start] + changed + original[end:])
            with self.subTest(changed=changed), self.assertRaises(ValueError):
                PACKAGING.document_files(self.root)

    def test_invalid_or_incomplete_source_record_is_rejected(self):
        path = self.root / PACKAGING.SOURCE_RECORD
        original = json.loads(path.read_text())
        for field, value in (("schema", 2), ("name", "other"), ("version", "0.3.0"),
                             ("license", "MIT"), ("archive_sha256", "invalid"),
                             ("files", {}), ("files", [])):
            record = dict(original, **{field: value})
            path.write_text(json.dumps(record))
            with self.subTest(field=field), self.assertRaises(ValueError):
                PACKAGING.document_files(self.root)
        for malformed in ("null", "[]", "{"):
            path.write_text(malformed)
            with self.assertRaises(ValueError):
                PACKAGING.document_files(self.root)

    def test_symlinked_source_file_and_parent_are_rejected(self):
        path = self.root / PACKAGING.SOURCE_DIR / "LICENSE.txt"
        original = path.read_bytes()
        path.unlink()
        path.symlink_to(PACKAGING.ROOT / PACKAGING.SOURCE_DIR / "LICENSE.txt")
        with self.assertRaisesRegex(ValueError, "Symlinked"):
            PACKAGING.document_files(self.root)
        path.unlink()
        path.write_bytes(original)
        (self.root / "third-party").rename(self.root / "real-third-party")
        (self.root / "third-party").symlink_to(self.root / "real-third-party", target_is_directory=True)
        with self.assertRaisesRegex(ValueError, "Symlinked"):
            PACKAGING.document_files(self.root)

    def test_missing_source_blocks_both_archive_targets_without_output(self):
        (self.root / PACKAGING.SOURCE_DIR / "src/lib.rs").unlink()
        binary = self.root / "binary"
        for target in PACKAGING.TARGETS:
            binary.write_bytes(linux_elf() if target.startswith("x86_64") else
                               b"\xcf\xfa\xed\xfe" + struct.pack("<I", 0x100000C))
            output = self.root / target
            with patch.object(PACKAGING.subprocess, "check_output", return_value="raquet 0.2.0\n"), \
                    self.assertRaisesRegex(ValueError, "Missing regular"):
                PACKAGING.make_archive(self.root, binary, target, output)
            self.assertFalse(output.exists())

    def test_static_linux_archive_keeps_the_same_source_payload(self):
        binary = self.root / "binary"
        binary.write_bytes(linux_elf())
        with patch.object(PACKAGING.subprocess, "check_output", return_value="raquet 0.2.0\n"):
            archive = PACKAGING.make_archive(self.root, binary, "x86_64-unknown-linux-musl",
                                             self.root / "linux-output")
        with tarfile.open(archive) as tar:
            for name, data in PACKAGING.document_files(self.root).items():
                self.assertEqual(tar.extractfile("raquet-0.2.0-x86_64-unknown-linux-musl/" + name).read(), data)


class NativeNoticeTests(unittest.TestCase):
    setUp = BundledSourceTests.setUp

    def test_repository_notice_originals_and_scope_are_preserved(self):
        files = PACKAGING.document_files(PACKAGING.ROOT)
        prefix = PACKAGING.NOTICE_DIR + "/"
        for name in PACKAGING.NOTICE_FILES:
            self.assertTrue(files[prefix + name])
        self.assertIn(b"not the complete third-party", files[prefix + "README.md"])
        for version in ("1.94.0", "1.99.0", "1.99.1", "1.100.0"):
            self.assertIn(b"Copyright notices for The Rust Standard Library",
                          files[prefix + f"rust/{version}-COPYRIGHT-library.html"])

    def test_every_altered_original_is_rejected(self):
        for name in PACKAGING.NOTICE_FILES:
            path = self.root / PACKAGING.NOTICE_DIR / name
            original = path.read_bytes()
            path.write_bytes(original + b"\n")
            with self.subTest(name=name), self.assertRaisesRegex(ValueError, "checksum mismatch"):
                PACKAGING.document_files(self.root)
            path.write_bytes(original)

    def test_unrelated_lock_drift_requires_new_review(self):
        path = self.root / "Cargo.lock"
        path.write_bytes(path.read_bytes() + b"\n# changed lock\n")
        with self.assertRaisesRegex(ValueError, "review is stale"):
            PACKAGING.document_files(self.root)

    def test_incomplete_duplicate_unsafe_and_nonportable_records_fail(self):
        path = self.root / PACKAGING.NOTICE_DIR / "manifest.json"
        original = json.loads(path.read_text())
        item = original["files"][0]
        cases = [[], original["files"] + [item],
                 [dict(item, path="../../outside")],
                 [dict(item, path=["bad"])],
                 [dict(item, sha256="bad")],
                 [dict(item, source="/personal/location")],
                 [dict(item, archive_sha256="bad")]]
        for entries in cases:
            path.write_text(json.dumps(dict(original, files=entries)))
            with self.subTest(entries=entries), self.assertRaises(ValueError):
                PACKAGING.document_files(self.root)
        for content in ("null", "[]", "{", json.dumps(dict(original, schema=2)),
                        json.dumps(dict(original, status="approved"))):
            path.write_text(content)
            with self.assertRaises(ValueError):
                PACKAGING.document_files(self.root)

    def test_symlinked_notice_is_rejected(self):
        name = PACKAGING.NOTICE_DIR + "/aws-lc-sys/fiat-LICENSE"
        path = self.root / name
        path.unlink()
        path.symlink_to(PACKAGING.ROOT / name)
        with self.assertRaisesRegex(ValueError, "Symlinked"):
            PACKAGING.document_files(self.root)

    def test_missing_notice_blocks_both_archive_targets(self):
        (self.root / PACKAGING.NOTICE_DIR / "musl-1.2.5/COPYRIGHT").unlink()
        binary = self.root / "binary"
        for target in PACKAGING.TARGETS:
            binary.write_bytes(linux_elf() if target.startswith("x86_64") else
                               b"\xcf\xfa\xed\xfe" + struct.pack("<I", 0x100000C))
            output = self.root / target
            with patch.object(PACKAGING.subprocess, "check_output", return_value="raquet 0.2.0\n"), \
                    self.assertRaisesRegex(ValueError, "Missing regular"):
                PACKAGING.make_archive(self.root, binary, target, output)
            self.assertFalse(output.exists())


class DistributionNoticeTests(unittest.TestCase):
    setUp = BundledSourceTests.setUp

    def test_actual_bundle_preserves_original_credits_and_review_boundaries(self):
        files = PACKAGING.document_files(PACKAGING.ROOT)
        text = files[PACKAGING.DISTRIBUTION_NOTICES + "/NOTICES.txt"]
        for value in (b"Copyright (c) Steven Sheldon", b"Copyright 2026 Mads Marquart",
                      b"Apache License v2.0 with LLVM Exceptions", b"compiler-builtins", b"musl-1.2.5"):
            self.assertIn(value, text)
        record = json.loads(files[PACKAGING.DISTRIBUTION_NOTICES + "/manifest.json"])
        self.assertEqual(len(record["packages"]), 228)
        notices = {p["name"]: {f["path"] for f in p["files"]} for p in record["packages"]}
        self.assertTrue({".licenses/ChenYuheng-MIT", ".licenses/ChenYuheng-Apache",
                         ".licenses/Ethiraric-MIT", ".licenses/Ethiraric-Apache"} <= notices["granit-parser"])
        self.assertIn("LICENSE-WHATWG", notices["encoding_rs"])
        self.assertIn("LICENSE-MIT", notices["serde-saphyr"])
        self.assertIn(b"Bourumir Wyngs", text)
        self.assertEqual(len(record["runtime_sources"]), 14)
        self.assertTrue(record["open_reviews"])

    def test_missing_changed_or_symlinked_bundle_is_rejected(self):
        path = self.root / PACKAGING.DISTRIBUTION_NOTICES / "NOTICES.txt"
        original = path.read_bytes()
        path.write_bytes(original + b"changed")
        with self.assertRaisesRegex(ValueError, "checksum mismatch"):
            PACKAGING.document_files(self.root)
        path.unlink()
        with self.assertRaisesRegex(ValueError, "Missing regular"):
            PACKAGING.document_files(self.root)
        path.symlink_to(PACKAGING.ROOT / PACKAGING.DISTRIBUTION_NOTICES / "NOTICES.txt")
        with self.assertRaisesRegex(ValueError, "Symlinked"):
            PACKAGING.document_files(self.root)

    def test_bad_coverage_or_identity_is_rejected(self):
        path = self.root / PACKAGING.DISTRIBUTION_NOTICES / "manifest.json"
        original = path.read_text()
        for case in ("missing", "duplicate", "unknown", "empty", "runtime", "lock", "schema"):
            record = json.loads(original)
            if case == "missing": record["packages"].pop()
            if case == "duplicate": record["packages"][-1] = record["packages"][0]
            if case == "unknown": record["packages"][0]["name"] = "not-in-lock"
            if case == "empty": record["packages"][0]["files"] = []
            if case == "runtime": record["runtime_sources"].pop()
            if case == "lock": record["cargo_lock_sha256"] = "changed"
            if case == "schema": record["schema"] = 2
            path.write_text(json.dumps(record))
            with self.subTest(case=case), self.assertRaises(ValueError):
                PACKAGING.document_files(self.root)

    def test_runtime_provenance_cannot_be_replaced_by_duplicate_or_unknown_sources(self):
        path = self.root / PACKAGING.DISTRIBUTION_NOTICES / "manifest.json"
        original = path.read_text()
        for case in ("duplicate", "unknown", "archive-hash", "file-hash", "empty", "malformed"):
            record = json.loads(original)
            runtime = record["runtime_sources"]
            if case == "duplicate": runtime[-1] = runtime[0]
            if case == "unknown": runtime[-1]["source"] = "https://example.invalid/unreviewed"
            if case == "archive-hash": runtime[0]["archive_sha256"] = "0" * 64
            if case == "file-hash": runtime[-1]["files"][0]["sha256"] = "0" * 64
            if case == "empty": runtime[-1]["files"] = []
            if case == "malformed": runtime[-1] = None
            path.write_text(json.dumps(record))
            with self.subTest(case=case), self.assertRaises(ValueError):
                PACKAGING.document_files(self.root)


if __name__ == "__main__":
    unittest.main()
