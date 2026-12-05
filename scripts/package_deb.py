#!/usr/bin/env python3
"""Build a local amd64 Debian package from a trusted static release binary.

Requires Python 3 and dpkg-deb >= 1.19 on x86_64 Linux. Does not install,
publish, modify system configuration, or read user application data.
"""

import argparse
from datetime import datetime, timezone
from email.utils import format_datetime
import gzip
import hashlib
import io
import os
from pathlib import Path
import re
import shutil
import subprocess
import tempfile

from package_release import ROOT, document_files, project_version, source_bytes, validate_stripped_linux


MAINTAINER = "Bratish Goswami <bratishgoswami@gmail.com>"
DOC_DIR = "usr/share/doc/raquet"


def compress(data):
    # GzipFile fixes the OS header across Python versions, unlike the mtime=0
    # fast path in some versions of gzip.compress.
    result = io.BytesIO()
    with gzip.GzipFile(filename="", mode="wb", fileobj=result, mtime=0, compresslevel=9) as output:
        output.write(data)
    return result.getvalue()


def package_files(root, binary, revision, epoch):
    """Return an explicit payload; nothing under /etc or a user's data path."""
    if not re.fullmatch(r"[1-9][0-9]{0,8}", revision):
        raise ValueError("Debian revision must be a positive integer (default: 1)")
    if not isinstance(epoch, int) or not 0 <= epoch <= 2**31 - 1:
        raise ValueError("SOURCE_DATE_EPOCH must be an integer between 0 and 2147483647")
    root = Path(root).resolve()
    version = project_version(root)
    validate_stripped_linux(binary)
    files = {"usr/bin/raquet": binary}
    for name, data in document_files(root).items():
        destination = "copyright" if name == "LICENSE" else name
        files[DOC_DIR + "/" + destination] = data
    man = source_bytes(root, "docs/raquet.1")
    files["usr/share/man/man1/raquet.1.gz"] = compress(man)
    date = format_datetime(datetime.fromtimestamp(epoch, timezone.utc))
    changelog = (
        f"raquet ({version}-{revision}) unstable; urgency=medium\n\n"
        "  * Package the static amd64 executable for direct distribution.\n\n"
        f" -- {MAINTAINER}  {date}\n"
    )
    files[DOC_DIR + "/changelog.Debian.gz"] = compress(changelog.encode())
    installed_size = sum((len(data) + 1023) // 1024 for data in files.values())
    control = (
        "Package: raquet\n"
        f"Version: {version}-{revision}\n"
        "Architecture: amd64\n"
        f"Maintainer: {MAINTAINER}\n"
        "Section: net\nPriority: optional\n"
        "Depends: ca-certificates\n"
        f"Installed-Size: {installed_size}\n"
        "Homepage: https://raquet.in\n"
        "Description: interactive terminal HTTP client\n"
        " Edit requests, inspect responses, and reuse collections from a terminal.\n"
        " Supports a documented subset of Postman, Insomnia, Bruno, Yaak and\n"
        " OpenAPI imports. Requires an interactive terminal; no headless runner.\n"
    )
    return version, control, files


def make_deb(root, binary, output, revision="1", epoch=None):
    binary, output = Path(binary), Path(output)
    if output.exists() or any(p.is_symlink() for p in (output, *output.parents)):
        raise ValueError("Choose a new output directory without symlinks")
    if binary.is_symlink() or not binary.is_file():
        raise ValueError("Binary must be a regular file, not a symlink")
    if epoch is None:
        try:
            epoch = int(os.environ["SOURCE_DATE_EPOCH"])
        except (KeyError, ValueError) as error:
            raise ValueError("Set SOURCE_DATE_EPOCH to the selected source commit's Unix timestamp") from error
    version, control, files = package_files(root, binary.read_bytes(), revision, epoch)
    if not shutil.which("dpkg-deb"):
        raise ValueError("dpkg-deb is required; build this package on x86_64 Debian/Ubuntu")
    filename = f"raquet_{version}-{revision}_amd64.deb"
    with tempfile.TemporaryDirectory(prefix="raquet-deb-") as temporary:
        temporary = Path(temporary)
        stage = temporary / "root"
        for name, data in files.items():
            path = stage / name
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes(data)
            path.chmod(0o755 if name == "usr/bin/raquet" else 0o644)
        # Execute the exact copied bytes that will ship, never a mocked filename.
        actual = subprocess.check_output(
            [str(stage / "usr/bin/raquet"), "--version"], text=True, timeout=10
        ).strip()
        if actual != "raquet " + version:
            raise ValueError("Binary version does not match Cargo.toml")
        metadata = stage / "DEBIAN"
        metadata.mkdir()
        (metadata / "control").write_text(control, encoding="utf-8")
        # Dpkg's file-integrity format, not an authenticity or security checksum.
        sums = "".join(hashlib.md5(data, usedforsecurity=False).hexdigest() + "  " + name + "\n"
                       for name, data in sorted(files.items()))
        (metadata / "md5sums").write_text(sums, encoding="ascii")
        for path in [stage, *stage.rglob("*")]:
            path.chmod(0o755 if path.is_dir() or path == stage / "usr/bin/raquet" else 0o644)
            os.utime(path, (epoch, epoch))
        candidate = temporary / filename
        subprocess.run(
            ["dpkg-deb", "--root-owner-group", "--uniform-compression", "-Zgzip", "-z9",
             "--build", str(stage), str(candidate)],
            env=dict(os.environ, SOURCE_DATE_EPOCH=str(epoch), LC_ALL="C"),
            check=True, timeout=120,
        )
        data = candidate.read_bytes()
    output.mkdir(parents=True, exist_ok=False)
    result = output / filename
    with result.open("xb") as handle:
        handle.write(data)
    with (output / "SHA256SUMS").open("x", encoding="ascii") as handle:
        handle.write(hashlib.sha256(data).hexdigest() + "  " + filename + "\n")
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__,
                                     epilog="Set SOURCE_DATE_EPOCH to the source commit's Unix timestamp.")
    parser.add_argument("--binary", type=Path, required=True,
                        help="Stripped, static x86_64 Linux raquet executable")
    parser.add_argument("--output", type=Path, required=True,
                        help="New directory for the .deb and SHA256SUMS; must not already exist")
    parser.add_argument("--revision", default="1", help="Positive Debian packaging revision")
    args = parser.parse_args()
    try:
        print(make_deb(ROOT, args.binary, args.output, args.revision))
    except (ValueError, OSError, subprocess.SubprocessError) as error:
        parser.exit(1, "Debian packaging stopped: " + str(error) + "\n")


if __name__ == "__main__":
    main()
