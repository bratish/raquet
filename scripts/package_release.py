#!/usr/bin/env python3
"""Create a versioned binary archive and checksum without publishing anything."""

import argparse
import gzip
import hashlib
import io
import json
from pathlib import Path
import re
import struct
import subprocess
import tarfile


ROOT = Path(__file__).resolve().parent.parent
TARGETS = ("aarch64-apple-darwin", "x86_64-unknown-linux-musl")
SOURCE_DIR = "third-party/option-ext-0.2.0"
SOURCE_RECORD = "third-party/option-ext-source.json"
SOURCE_FILES = ("Cargo.toml.orig", "LICENSE.txt", "README.md", "src/lib.rs", "src/impl.rs")
NOTICE_DIR = "third-party/native-notices"
DISTRIBUTION_NOTICES = "third-party/notices"
RUNTIME_SOURCES = {
    "https://static.rust-lang.org/dist/rust-src-1.94.0.tar.xz": "9412e2f7ad3aac30ad895006d5ef4ce05d044fed48141a41472936d1e1f63cb7",
    "https://static.rust-lang.org/dist/rust-src-1.99.0.tar.xz": "3f1f9b7ed48f4596fc87889b7b3c61747336a55c9c22db1ab0c697e0aadb77aa",
    "https://static.rust-lang.org/dist/rust-src-1.99.1.tar.xz": "e485a88c45db546b73571df7bebfcb4454ba4fb552c492e25fc5b00eeb5bf22d",
    "https://static.rust-lang.org/dist/rust-src-1.100.0.tar.xz": "107afa7819b500c573b21a160b08f1a20bc2dfd99550717e1ffbbdb09da7ec6e",
    "https://musl.libc.org/releases/musl-1.2.5.tar.gz": "a9a118bbe84d8764da0ea0d28b3ab3fae8477fc7e4085d90102b8596fc7c75e4",
}
for revision, begin_hash in (
    ("00d23d10dc48c6bb9d57ba96d4a748d85d77d0c7", "3c6e3dc6145c336c0c042674665f11342104ec23142f8e28a71ad8617c8b4044"),
    ("1b9c0d5ff9bbe7634aead059efe6b11a7eeba145", "914d5440e1d1009aa63ab2597026d02fe0d4b772ac648a1d4dd16b0a6add2c6b"),
    ("0a5579eb649d3634a9c30ac873300cc2944fa070", "914d5440e1d1009aa63ab2597026d02fe0d4b772ac648a1d4dd16b0a6add2c6b"),
):
    for filename, checksum in (
        ("LICENSE.TXT", "1a8f1058753f1ba890de984e48f0242a3a5c29a6a8f2ed9fd813f36985387e8d"),
        ("lib/builtins/crtbegin.c", begin_hash),
        ("lib/builtins/crtend.c", "6d5a61b8f2f6fa541a12ec52aea40b5085e40fcf8626984d318523cb30335d06"),
    ):
        RUNTIME_SOURCES[f"https://raw.githubusercontent.com/rust-lang/llvm-project/{revision}/compiler-rt/{filename}"] = checksum
NOTICE_FILES = (
    "aws-lc-rs/LICENSE", "aws-lc-sys/LICENSE", "aws-lc-sys/aws-lc-LICENSE",
    "aws-lc-sys/fiat-LICENSE", "yaml/serde_norway-LICENSE-MIT",
    "yaml/unsafe-libyaml-norway-LICENSE-MIT", "yaml/libyaml-LICENSE",
    "musl-1.2.5/COPYRIGHT", "rust/LICENSE-MIT",
    "rust/1.94.0-COPYRIGHT-library.html", "rust/1.99.0-COPYRIGHT-library.html",
    "rust/1.99.1-COPYRIGHT-library.html",
    "rust/1.100.0-COPYRIGHT-library.html",
    "musl-1.2.5/musl-cve-2026-6042.diff", "musl-1.2.5/musl-cve-2026-40200.diff",
    "musl-1.2.5/musl-cve-2026-107891.diff",
)
DOCUMENTS = (
    "LICENSE", "README.md", "COMMANDS.md", "THEMING.md", "config.example.toml",
    "third-party/README.md", SOURCE_RECORD,
    *(SOURCE_DIR + "/" + name for name in SOURCE_FILES),
    NOTICE_DIR + "/README.md", NOTICE_DIR + "/manifest.json",
    *(NOTICE_DIR + "/" + name for name in NOTICE_FILES),
    *(DISTRIBUTION_NOTICES + "/" + name for name in ("README.md", "NOTICES.txt", "manifest.json")),
)


def source_bytes(root, name):
    path = root / name
    if any(p.is_symlink() for p in (path, *path.parents) if p != root and root in p.parents):
        raise ValueError("Symlinked package input: " + name)
    if not path.is_file():
        raise ValueError("Missing regular package input: " + name)
    return path.read_bytes()


def document_files(root):
    """Require original source/notices, not infer legal or toolchain clearance."""
    root = Path(root).resolve()
    files = {name: source_bytes(root, name) for name in DOCUMENTS}
    record = json.loads(files[SOURCE_RECORD])
    if (not isinstance(record, dict) or record.get("schema") != 1
            or record.get("name") != "option-ext" or record.get("version") != "0.2.0"
            or record.get("license") != "MPL-2.0"
            or not isinstance(record.get("files"), dict)
            or set(record["files"]) != set(SOURCE_FILES)
            or not isinstance(record.get("archive_sha256"), str)
            or not re.fullmatch(r"[0-9a-f]{64}", record["archive_sha256"])):
        raise ValueError("Invalid option-ext source record; review the bundled source")
    lock = source_bytes(root, "Cargo.lock").decode("utf-8")
    entries = [entry for entry in lock.split("[[package]]")
               if re.search(r'^name = "option-ext"$', entry, re.MULTILINE)]
    if len(entries) != 1:
        raise ValueError("Expected one locked option-ext dependency; review the bundled source")
    for key, value in (("version", record["version"]),
                       ("checksum", record["archive_sha256"]),
                       ("source", "registry+https://github.com/rust-lang/crates.io-index")):
        if not re.search(r"^" + key + r' = "' + re.escape(value) + r'"$', entries[0], re.MULTILINE):
            raise ValueError("Locked option-ext differs from the bundled source: " + key)
    for name, digest in record["files"].items():
        if hashlib.sha256(files[SOURCE_DIR + "/" + name]).hexdigest() != digest:
            raise ValueError("Bundled option-ext source checksum mismatch: " + name)
    validate_notice_supplement(files, lock.encode("utf-8"))
    validate_distribution_notices(files, lock.encode("utf-8"))
    return files


def validate_distribution_notices(files, lock):
    record = json.loads(files[DISTRIBUTION_NOTICES + "/manifest.json"])
    if (not isinstance(record, dict) or record.get("schema") != 1
            or record.get("cargo_lock_sha256") != hashlib.sha256(lock).hexdigest()
            or not isinstance(record.get("packages"), list)
            or not isinstance(record.get("runtime_sources"), list)
            or not isinstance(record.get("open_reviews"), list)):
        raise ValueError("Invalid or stale distribution notice manifest")
    if record.get("bundle_sha256") != hashlib.sha256(files[DISTRIBUTION_NOTICES + "/NOTICES.txt"]).hexdigest():
        raise ValueError("Distribution notice checksum mismatch")
    locked = set(re.findall(r'\[\[package\]\]\s+name = "([^"\n]+)"\s+version = "([^"\n]+)"', lock.decode("utf-8")))
    seen = set()
    for package in record["packages"]:
        if not isinstance(package, dict) or not isinstance(package.get("name"), str) or not isinstance(package.get("version"), str):
            raise ValueError("Invalid distribution notice package")
        identity = (package["name"], package["version"])
        if identity not in locked or identity in seen or not package.get("files"):
            raise ValueError("Duplicate, stale or empty distribution notice package")
        seen.add(identity)
    # This reviewed scope is lock-bound. A changed graph requires deliberate review.
    if len(seen) != 218 or len(record["runtime_sources"]) != len(RUNTIME_SOURCES):
        raise ValueError("Incomplete distribution notice coverage")
    runtime_seen = set()
    for runtime in record["runtime_sources"]:
        if (not isinstance(runtime, dict) or not isinstance(runtime.get("source"), str)
                or runtime["source"] not in RUNTIME_SOURCES
                or runtime["source"] in runtime_seen or not isinstance(runtime.get("files"), list)
                or not runtime["files"]):
            raise ValueError("Invalid or duplicate runtime notice source")
        runtime_seen.add(runtime["source"])
        expected = RUNTIME_SOURCES[runtime["source"]]
        if "archive_sha256" in runtime:
            matched = runtime["archive_sha256"] == expected
        else:
            matched = all(isinstance(f, dict) and f.get("sha256") == expected for f in runtime["files"])
        if not matched:
            raise ValueError("Runtime notice source checksum differs from reviewed provenance")


def validate_notice_supplement(files, lock):
    record = json.loads(files[NOTICE_DIR + "/manifest.json"])
    if (not isinstance(record, dict)
            or set(record) != {"schema", "status", "cargo_lock_sha256", "files"}
            or record["schema"] != 1
            or record["status"] != "notice-supplement-not-release-clearance"
            or not isinstance(record["files"], list)):
        raise ValueError("Invalid native notice manifest")
    if record["cargo_lock_sha256"] != hashlib.sha256(lock).hexdigest():
        raise ValueError("Native notice review is stale: Cargo.lock changed")
    seen = set()
    for entry in record["files"]:
        if (not isinstance(entry, dict)
                or set(entry) not in ({"path", "sha256", "source"},
                                     {"path", "sha256", "source", "archive_sha256"})
                or not isinstance(entry["path"], str)
                or entry["path"] not in NOTICE_FILES or entry["path"] in seen):
            raise ValueError("Invalid, duplicate or unexpected native notice path")
        seen.add(entry["path"])
        for field in ("sha256", "archive_sha256"):
            if field in entry and (not isinstance(entry[field], str)
                                  or not re.fullmatch(r"[0-9a-f]{64}", entry[field])):
                raise ValueError("Invalid native notice checksum")
        source = entry["source"]
        if not isinstance(source, str) or not re.fullmatch(
                r"(?:crate:[a-zA-Z0-9_.@:/-]+|"
                r"rust-distribution:[a-zA-Z0-9_.:/-]+|"
                r"https://(?:raw\.githubusercontent\.com|musl\.libc\.org)/[a-zA-Z0-9_./#-]+)", source):
            raise ValueError("Native notice provenance must be portable")
        if hashlib.sha256(files[NOTICE_DIR + "/" + entry["path"]]).hexdigest() != entry["sha256"]:
            raise ValueError("Native notice checksum mismatch: " + entry["path"])
    if seen != set(NOTICE_FILES):
        raise ValueError("Incomplete native notice manifest")


def project_version(root=ROOT):
    manifest = (root / "Cargo.toml").read_text(encoding="utf-8")
    package = manifest.split("[package]", 1)[1].split("\n[", 1)[0]
    match = re.search(r'^version\s*=\s*"(\d+\.\d+\.\d+)"', package, re.MULTILINE)
    if not match:
        raise ValueError("Expected a stable three-part package version")
    return match.group(1)


def validate_static_linux(data):
    """Reject dynamic dependencies before labeling an ELF as a static download.

    Parse ELF64 directly so archive validation also works without readelf.
    This checks linkage/architecture, not compiler provenance or runtime data.
    """
    if (len(data) < 64 or data[:7] != b"\x7fELF\x02\x01\x01"
            or struct.unpack_from("<HHI", data, 16) not in ((2, 62, 1), (3, 62, 1))):
        raise ValueError("Expected an executable x86_64 ELF64 binary")
    offset = struct.unpack_from("<Q", data, 32)[0]
    header_size, entry_size, count = struct.unpack_from("<HHH", data, 52)
    if (header_size != 64 or entry_size != 56 or not 0 < count < 65535
            or offset < 64 or offset + count * entry_size > len(data)):
        raise ValueError("Invalid ELF program header table")
    has_load = False
    for index in range(count):
        kind, _, start, _, _, size, _, _ = struct.unpack_from(
            "<IIQQQQQQ", data, offset + index * entry_size)
        if start + size > len(data):
            raise ValueError("Truncated ELF segment")
        has_load |= kind == 1  # PT_LOAD
        if kind == 3:  # PT_INTERP
            raise ValueError("Linux release must not require a dynamic interpreter")
        if kind == 2:  # PT_DYNAMIC (also present in static PIE executables)
            if size == 0 or size % 16:
                raise ValueError("Invalid ELF dynamic table")
            terminated = False
            for position in range(start, start + size, 16):
                tag, _ = struct.unpack_from("<qQ", data, position)
                if tag == 0:  # DT_NULL
                    terminated = True
                    break
                if tag == 1:  # DT_NEEDED
                    raise ValueError("Linux release must not require shared libraries")
            if not terminated:
                raise ValueError("Unterminated ELF dynamic table")
    if not has_load:
        raise ValueError("ELF executable has no loadable segment")


def validate_stripped_linux(data):
    """Require the release profile's stripped ELF, without modifying input bytes."""
    validate_static_linux(data)
    offset = struct.unpack_from("<Q", data, 40)[0]
    entry_size, count = struct.unpack_from("<HH", data, 58)
    if offset == 0 and count == 0:
        return  # A stripped executable may omit its section table altogether.
    if (offset < 64 or entry_size != 64 or not 0 < count < 65535
            or offset + count * entry_size > len(data)):
        raise ValueError("Invalid or unsupported ELF section header table")
    for index in range(count):
        kind = struct.unpack_from("<I", data, offset + index * entry_size + 4)[0]
        if kind == 2:  # SHT_SYMTAB, distinct from the runtime SHT_DYNSYM table.
            raise ValueError("Linux release must be symbol-stripped; use cargo build --release")


def validate_binary(data, target):
    if target not in TARGETS:
        raise ValueError("Unsupported release target")
    if target == "aarch64-apple-darwin":
        valid = len(data) >= 8 and data[:4] == b"\xcf\xfa\xed\xfe" and struct.unpack("<I", data[4:8])[0] == 0x100000C
    else:
        validate_stripped_linux(data)
        return
    if not valid:
        raise ValueError("Binary architecture/format does not match the release target")


def make_archive(root, binary, target, output):
    root, binary, output = Path(root), Path(binary), Path(output)
    version = project_version(root)
    if binary.is_symlink() or not binary.is_file():
        raise ValueError("Binary must be a regular file, not a symlink")
    data = binary.read_bytes()
    validate_binary(data, target)
    # Run on the target platform so this checks the actual executable, not its filename.
    actual = subprocess.check_output([str(binary.resolve()), "--version"], text=True, timeout=10).strip()
    if actual != "raquet " + version:
        raise ValueError("Binary version does not match Cargo.toml")
    files = {"raquet": data}
    files.update(document_files(root))
    files["BUILD.txt"] = ("Raquet " + version + "\nTarget: " + target + "\n").encode()
    if output.exists() or any(p.is_symlink() for p in (output, *output.parents)):
        raise ValueError("Choose a new output directory without symlinks")
    output.mkdir(parents=True, exist_ok=False)
    name = "raquet-" + version + "-" + target
    archive = output / (name + ".tar.gz")
    with archive.open("xb") as raw:
        with gzip.GzipFile(filename="", mode="wb", fileobj=raw, mtime=0) as compressed:
            with tarfile.open(fileobj=compressed, mode="w") as tar:
                for filename, content in sorted(files.items()):
                    entry = tarfile.TarInfo(name + "/" + filename)
                    entry.size = len(content)
                    entry.mode = 0o755 if filename == "raquet" else 0o644
                    tar.addfile(entry, io.BytesIO(content))
    checksum = hashlib.sha256(archive.read_bytes()).hexdigest()
    with (output / "SHA256SUMS").open("x", encoding="utf-8") as handle:
        handle.write(checksum + "  " + archive.name + "\n")
    return archive


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--target", choices=TARGETS, required=True)
    parser.add_argument("--binary", type=Path, required=True,
                        help="Built raquet executable for the selected target; must run on this host")
    parser.add_argument("--output", type=Path, required=True,
                        help="New directory for the archive and SHA256SUMS; must not already exist")
    args = parser.parse_args()
    try:
        print(make_archive(ROOT, args.binary, args.target, args.output))
    except (ValueError, OSError, subprocess.SubprocessError) as error:
        parser.exit(1, "Packaging stopped: " + str(error) + "\n")


if __name__ == "__main__":
    main()
