# Building against Debian's Rust packages

The ordinary upstream build uses Cargo.lock and crates.io. The
[sid patch](sid-crates.patch) is for a Debian packager building from the
crate sources in `/usr/share/cargo/registry`. Don't apply it to a normal
Cargo build. This directory is not a complete Debian source package.

The patch was tested against Debian unstable on amd64 on 2026-12-18. It
switches four version requirements to lines Debian supplies (base64 0.23,
dirs 6, jiff 1, signal-hook 0.4), updates Jiff's timestamp display call,
and uses Debian's ring provider in two TLS **test fixtures**. It does not
change which certificates Raquet accepts. The OpenAPI parser itself needed
no Debian-specific changes.

In a **disposable checkout** inside a sid builder with the development
packages and requested crate features installed, run:

```sh
git apply --check packaging/debian/sid-crates.patch
git apply packaging/debian/sid-crates.patch
mv Cargo.lock Cargo.lock.upstream
cargo --config 'source.crates-io.replace-with="debian"' \
      --config 'source.debian.directory="/usr/share/cargo/registry"' \
      generate-lockfile --offline
cargo --config 'source.crates-io.replace-with="debian"' \
      --config 'source.debian.directory="/usr/share/cargo/registry"' \
      test --locked --offline
```

Use normal loopback networking and a working `localhost` entry for the
HTTP/TLS tests. The Linux clipboard test additionally needs a disposable
X server; it is intentionally skipped by default. Keep the resulting
Debian lockfile in the packaging build, not in upstream's source tree.
Recheck the patch when sid or Raquet changes.
