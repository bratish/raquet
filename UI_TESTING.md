# Testing

Run the suite with `cargo test --locked`. Tests use in-memory application state or temporary directories. HTTP tests start loopback servers; they do not call public APIs.

## UI tests

`tests/ui_flow_tests.rs` sends keyboard events to `App::in_memory()` and renders the result with Ratatui's `TestBackend`. Assertions check state and visible text. Three snapshots cover the initial screen, method selector, and collection list.

```sh
cargo test --locked --test ui_flow_tests
```

When an intentional UI change affects a snapshot, review the diff first. Then regenerate the snapshots:

```sh
INSTA_UPDATE=always cargo test --locked --test ui_flow_tests
git diff -- tests/snapshots
```

Keep snapshots independent of personal configuration, collection names, history, and credentials.

## Terminal lifecycle tests

On macOS and Linux, `tests/terminal_lifecycle.rs` launches the real executable in
an isolated pseudo-terminal and uses temporary data and loopback HTTP servers:

```sh
cargo test --locked --test terminal_lifecycle
```

The PTY tests check bracketed-paste non-execution, SSH-mode OSC 52 output, normal quit and OS-delivered SIGINT, SIGTERM and SIGHUP,
both idle and during a waiting request. They verify restored terminal attributes,
alternate-screen exit, disabled mouse capture and bracketed-paste mode, a visible cursor and exit status.
Signal exits return `128 + signal`; normal quit returns zero. Keyboard Ctrl+C
remains a UI shortcut and is not the same as an externally delivered SIGINT.
The tests need permission to create PTYs and bind loopback sockets.

Two cases close the PTY master **without sending a signal**, while idle and
during a pending HTTP request. The child must exit within three seconds with
status 129. Checking settings or cursor output after the terminal has gone
is not meaningful; the separate signal and quit tests check restoration on
a live terminal. A detached tmux client leaves the pane's PTY alive, so
Raquet should stay usable in that pane.

Signal handlers only set a shutdown flag; the input loop performs the exit so
the terminal guard can run. Shutdown waits for the loop to regain control; it
cannot interrupt arbitrary blocking filesystem operations. SIGKILL cannot be
handled. These tests do not establish behavior on other operating systems or
replace testing over a real SSH connection.

Linux additionally runs five executable tests in `tests/support/linux_transport.rs`:
trusted private CA, untrusted CA, wrong hostname, missing CA bundle with HTTP/HTTPS,
and hostname resolution. Certificates are generated for each test. These tests
do not modify system trust or use public APIs. The parent shell's proxy and CA
overrides are replaced with isolated synthetic trust inputs on Linux. The empty
store test records the current limitation: both HTTP and HTTPS fail before
connecting because the shared client initializes trust for both protocols.
No certificate-verification bypass is used.

## Clipboard qualification

`cargo test --locked --test clipboard_tests` and the clipboard module's unit tests
use disabled backends, in-memory fakes or captured terminal output; they do not
read or overwrite a developer's clipboard. The PTY tests also force isolated
clipboard modes. They verify emitted OSC 52 bytes, not a real terminal's consent
or local clipboard contents.

On Linux, a separate ignored test requires an explicitly opted-in, disposable
X server with no clipboard manager or real user data:

```sh
RAQUET_TEST_X11=1 DISPLAY=<isolated-display> cargo test --locked --test clipboard_tests -- --ignored --exact native_x11_copy_remains_available_to_another_process
```

Do not use a personal desktop display. This test copies synthetic text twice and
reads it from separate processes while the owner remains alive. It is skipped
in the ordinary suite; record a separate result when executed.

Before release, also check real desktop and SSH/tmux sessions: copy Unicode and
multiline response text into another application; paste into URL/body/header and
command editors; confirm no automatic send/save/quit; deny terminal clipboard
permission and check the documented limitation. Exercise `auto`, `native`,
`terminal` and `off`. Terminal copy is capped at 64 KiB; paste events at 1 MiB.
Pure Wayland without XWayland needs a terminal supporting OSC 52 in this build;
native Wayland clipboard support is not claimed. Verify cleanup of bracketed
paste on normal exit and signals, and never change host clipboard/terminal policy
automatically to make a check pass.

## Static Linux release builds

`Cargo.toml` sets `strip = "symbols"` for the release profile. Both binary
archives and Debian packages consume that same build output; packaging never
strips or otherwise changes executable bytes. Normal dev/test builds retain
debugging information. For an optimized diagnostic build, use a separate target
directory with `CARGO_PROFILE_RELEASE_STRIP=none CARGO_PROFILE_RELEASE_DEBUG=2`;
do not substitute that executable for a distribution artifact.

Build on an x86_64 Linux host with stable Rust and a musl C compiler. On Ubuntu,
install `musl-tools` in addition to the usual native build tools:

```sh
rustup target add x86_64-unknown-linux-musl
export CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_LINKER=cc
export CC_x86_64_unknown_linux_musl=musl-gcc
python3 scripts/check_linux_toolchain.py
cargo test --locked --target x86_64-unknown-linux-musl
cargo build --release --locked --target x86_64-unknown-linux-musl
python3 scripts/package_release.py --target x86_64-unknown-linux-musl --binary target/x86_64-unknown-linux-musl/release/raquet --output dist/new-linux-candidate
```

Keep native C compilation and final Rust linking separate. `musl-gcc` supplies
musl headers for native dependencies; `cc` performs the final link using Rust's
self-contained musl runtime/startup objects. Ubuntu 22.04's `musl-gcc` wrapper
does not correctly handle Rust's static-PIE link invocation and can inject
`/lib/ld-musl-x86_64.so.1`, producing a startup crash. Do not switch the Rust
target to GNU or disable PIE to work around it. The small preflight checks
static ELF linkage and startup using the selected compiler/linker environment;
the full Cargo and packaged-binary tests remain required. See
[the upstream report](https://github.com/rust-lang/rust/issues/95926).

The packager rejects an ELF with a dynamic interpreter or `DT_NEEDED` shared
libraries, as well as malformed headers and wrong architectures. Static PIE
executables are allowed; having an ELF dynamic section alone does not mean an
executable needs shared libraries. Inspect with `readelf -lW` and `readelf -dW`.
Static linkage does not bundle CA certificates or establish a minimum kernel.
Both Linux packagers also reject an ELF containing the ordinary symbol table
(`SHT_SYMTAB`); runtime dynamic symbols remain allowed. Inspect sections with
`readelf -SW`. Recheck exact executable bytes after any profile/linker change.

`release-candidate.yml` also compiles the terminal test executable for musl,
extracts the candidate archive, and runs the pair in stock Ubuntu 22.04,
Debian 12 and Alpine 3.22 containers. They run as UID 65534, with no external
network, no capabilities, read-only input/root filesystems and a temporary
writable data directory. No compiler, Rust or Python is installed in those
runtime images. Containers share the runner's kernel; they do not replace
older-kernel VM or real SSH testing.

The test harness supplies generated CA certificates explicitly; the static
executable does not embed roots. A normal installation should provide its
distribution's `ca-certificates` package or an explicitly selected trust store.
Go is not needed to build, test or run Raquet. Workflow linting is an optional
maintainer check and can use a prebuilt `actionlint` executable.

The test-only `RAQUET_TEST_BINARY` selects the extracted executable rather than
the build-tree path. Inside these isolated containers, `RAQUET_TEST_DNS=1`
starts a synthetic loopback DNS server for `raquet.test`; the container's
resolver points to `127.0.0.1` and its unprivileged-port threshold is zero.
Without that setting, the hostname test uses `localhost`. Do not change the
host's resolver or port policy to run this case. These variables are read by
the test harness, not by Raquet.

## Debian packages

On x86_64 Debian/Ubuntu, use Python 3 and `dpkg-deb` (at least 1.19) to package
the reviewed static executable. No root permissions are needed to build:

```sh
export SOURCE_DATE_EPOCH="$(git show -s --format=%ct HEAD)"
python3 scripts/package_deb.py --binary target/x86_64-unknown-linux-musl/release/raquet --output dist/new-debian-candidate
```

For a source export without Git, supply the recorded source timestamp instead.
The script checks stripped static x86_64 ELF linkage and executes the copied binary's
`--version`, so run it on the target platform and use only a trusted build.
It refuses existing/symlinked outputs and emits `raquet_0.2.0-1_amd64.deb` plus
`SHA256SUMS`. The package has root-owned files, a man page, documentation and
the project licence. It declares `ca-certificates`, contains no maintainer
scripts or global configuration, and does not manage per-user data.

Build twice with identical inputs and timestamp and compare the `.deb` bytes.
Compression/packaging tool versions can affect reproducibility; record them.
Use `dpkg-deb --info <package>` and `dpkg-deb --contents <package>` to inspect
the result. Python payload/safety regressions run with the existing test command:

```sh
python3 -m unittest discover -s tests -p 'test_*.py' -v
```

The release-candidate workflow additionally builds revision `2` only as an
upgrade rehearsal, not as a second release asset. It runs
`scripts/verify_deb_install.sh` in fresh Ubuntu 22.04 and Debian 12 containers:
install with automatic CA dependency resolution, exercise `/usr/bin/raquet`
as an ordinary user, reinstall, upgrade, remove, install again and purge.
Synthetic data must remain byte-identical throughout. The script refuses
non-container or non-root execution, existing Raquet installations and runs
without `RAQUET_DEB_TEST=1`. Do not use a container holding valuable data.
Minimal-image documentation exclusions are overridden only for Raquet's own
doc/man paths in those APT invocations, so full installed-file integrity can
be checked. No persistent host or container package policy is changed.

The test-only `RAQUET_TEST_SYSTEM_TRUST=1` makes the static terminal harness use
the installed system CA store for ordinary HTTP requests. TLS-positive and
negative tests retain their explicit synthetic trust inputs. No compiler,
Rust or Python is installed in the package-test containers. The tests are
package-lifecycle checks, not a claim about migration from a prior published
application version or a signed APT repository. Hosted jobs still need to pass
for the selected release commit.

## Request and storage tests

`tests/release_regressions.rs` covers import-and-send, collection runs, cookies, request limits, text editing, and persistence. Each HTTP test owns its server, and each persistence test owns its data directory.

```sh
cargo test --locked --test release_regressions
```

Tests in `src/app/`, `src/data/`, and `src/ui/` cover command parsing, navigation, import conversion, environment substitution, and themes.

`tests/importer_tests.rs` covers the five format converters with committed fixtures. `tests/testbed_execution_tests.rs` loads imported requests through the application and captures 30 loopback requests, checking each format separately. `tests/integration_safety.rs` covers structured-body persistence, import rollback, disabled headers, config-path isolation, input bounds, and rejection of unsupported execution settings.

For manual checks, use the synthetic [testbed](tests/testbed/README.md); its server requires Python 3. The application does not require Python. The Python tests below check archive contents, target/version validation, checksums, and overwrite prevention without downloads or installation.

## Before a release

```sh
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
python3 -m unittest discover -s tests -p 'test_*.py' -v
cargo build --release --locked
cargo package --locked
```

Inspect the package file list with `cargo package --list`. Run `cargo audit` with an up-to-date RustSec database if cargo-audit is installed.

The manually dispatched `release-candidate.yml` workflow builds macOS Apple Silicon and Linux x86_64 archives and uploads them as temporary workflow artifacts. It does not publish a release. Check the actual archives, native-library requirements, installation, and real-terminal behavior before distributing them.

Also open Raquet in a real terminal and check clipboard access, mouse selection, scrolling, resizing, cookie editing, and terminal restoration on exit. Buffer snapshots cannot check terminal-specific behavior. A release needs platform checks on the systems you plan to support.
