#!/usr/bin/env python3
"""Check the native x86_64 Linux release linker before building dependencies."""

import os
from pathlib import Path
import platform
import subprocess
import tempfile

from package_release import validate_static_linux


def check_toolchain():
    if platform.system() != "Linux" or platform.machine() != "x86_64":
        raise ValueError("Run this check on the native x86_64 Linux build host")
    linker = os.environ.get("CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_LINKER", "cc")
    rustc = os.environ.get("RUSTC", "rustc")
    with tempfile.TemporaryDirectory(prefix="raquet-musl-probe-") as temporary:
        source = Path(temporary) / "probe.rs"
        binary = Path(temporary) / "probe"
        source.write_text('fn main() { println!("raquet-musl-probe"); }\n', encoding="utf-8")
        subprocess.run(
            [rustc, "--target", "x86_64-unknown-linux-musl", "-C", "linker=" + linker,
             str(source), "-o", str(binary)], check=True, timeout=60,
        )
        # Reject PT_INTERP/DT_NEEDED before executing a malformed static PIE.
        validate_static_linux(binary.read_bytes())
        result = subprocess.run([str(binary)], check=True, capture_output=True,
                                text=True, timeout=10)
        if result.stdout.strip() != "raquet-musl-probe":
            raise ValueError("Unexpected output from the musl startup probe")
    return linker


def main():
    try:
        linker = check_toolchain()
    except (ValueError, OSError, subprocess.SubprocessError) as error:
        raise SystemExit("Linux toolchain preflight failed: " + str(error)) from error
    print("Static musl startup passed with final linker: " + linker)


if __name__ == "__main__":
    main()
