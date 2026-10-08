#!/usr/bin/env bash
# Destructive only inside a fresh disposable root-owned test container.
# Usage: RAQUET_DEB_TEST=1 bash verify_deb_install.sh initial.deb revision2.deb smoke-dir
# smoke-dir contains the qualified raquet binary and static terminal-tests.
set -eEuo pipefail
trap 'echo "Package check failed at line $LINENO: $BASH_COMMAND" >&2' ERR

if [[ ${RAQUET_DEB_TEST:-} != 1 || $(id -u) != 0 ]] ||
   [[ ! -f /.dockerenv && ! -f /run/.containerenv ]]; then
  echo "Use an explicitly opted-in, disposable Debian/Ubuntu container as root." >&2
  exit 2
fi
initial=$(readlink -f "$1")
upgrade=$(readlink -f "$2")
smoke=$(readlink -f "$3")
[[ -f "$initial" && -f "$upgrade" && -x "$smoke/raquet" && -x "$smoke/terminal-tests" ]]
[[ $(dpkg --print-architecture) == amd64 ]]
if dpkg-query -W raquet >/dev/null 2>&1; then
  echo "Container already knows about raquet; use a fresh one." >&2
  exit 2
fi
for tool in cargo rustc cc python3; do
  if command -v "$tool"; then
    echo "Unexpected build/test language in runtime image: $tool" >&2
    exit 1
  fi
done
cat /etc/os-release
for package in "$initial" "$upgrade"; do
  [[ $(dpkg-deb -f "$package" Package) == raquet ]]
  [[ $(dpkg-deb -f "$package" Architecture) == amd64 ]]
  [[ $(dpkg-deb -f "$package" Depends) == ca-certificates ]]
  # No hooks, global configuration, service definitions or user-directory files.
  controls=$(dpkg-deb --ctrl-tarfile "$package" | tar -tf - | sort)
  [[ "$controls" == $'./\n./control\n./md5sums' ]]
  if dpkg-deb --fsys-tarfile "$package" | tar -tf - | grep -Ev '^\./($|usr(/|$))'; then
    echo "Unexpected package path" >&2
    exit 1
  fi
done
first_version=$(dpkg-deb -f "$initial" Version)
next_version=$(dpkg-deb -f "$upgrade" Version)
dpkg --compare-versions "$first_version" lt "$next_version"

# Deliberately synthetic files. These test package-operation preservation,
# not application schema migration from a previously published release.
data=$(mktemp -d /tmp/raquet-package-data.XXXXXX)
printf '[]\n' > "$data/collections.json"
printf '[]\n' > "$data/history.json"
printf '[app]\nhistory_size=10\n' > "$data/config.toml"
chown -R 65534:65534 "$data"
chmod 700 "$data"
chmod 600 "$data/collections.json" "$data/history.json" "$data/config.toml"
checks=$(mktemp /tmp/raquet-package-checks.XXXXXX)
(cd "$data" && sha256sum collections.json history.json config.toml) > "$checks"
preserved() {
  (cd "$data" && sha256sum -c "$checks")
  for name in collections.json history.json config.toml; do
    [[ $(stat -c '%u:%g:%a' "$data/$name") == 65534:65534:600 ]]
  done
}
installed() {
  [[ $(dpkg-query -W -f='${Status}' raquet) == 'install ok installed' ]]
  [[ $(dpkg-query -W -f='${Version}' raquet) == "$1" ]]
  local verification
  verification=$(dpkg -V raquet)
  if [[ -n "$verification" ]]; then
    printf '%s\n' "$verification" >&2
    return 1
  fi
  [[ $(stat -c '%u:%g:%a' /usr/bin/raquet) == 0:0:755 ]]
  local source_dir=/usr/share/doc/raquet/third-party
  [[ -s "$source_dir/README.md" && -s "$source_dir/option-ext-source.json" ]]
  for name in Cargo.toml.orig LICENSE.txt README.md src/lib.rs src/impl.rs; do
    [[ -s "$source_dir/option-ext-0.2.0/$name" ]]
  done
  for name in README.md manifest.json aws-lc-rs/LICENSE aws-lc-sys/LICENSE \
    aws-lc-sys/aws-lc-LICENSE aws-lc-sys/fiat-LICENSE \
    yaml/serde_norway-LICENSE-MIT yaml/unsafe-libyaml-norway-LICENSE-MIT \
    yaml/libyaml-LICENSE musl-1.2.5/COPYRIGHT rust/LICENSE-MIT \
    rust/1.94.0-COPYRIGHT-library.html rust/1.99.0-COPYRIGHT-library.html \
    rust/1.99.1-COPYRIGHT-library.html musl-1.2.5/musl-cve-2026-6042.diff \
    musl-1.2.5/musl-cve-2026-40200.diff rust/1.100.0-COPYRIGHT-library.html \
    musl-1.2.5/musl-cve-2026-107891.diff; do
    [[ -s "$source_dir/native-notices/$name" ]]
  done
  [[ -s /etc/ssl/certs/ca-certificates.crt ]]
  for name in README.md NOTICES.txt manifest.json; do
    [[ -s "$source_dir/notices/$name" ]]
  done
  cmp /usr/bin/raquet "$smoke/raquet"
  /usr/bin/raquet --version
  /usr/bin/raquet --help
  preserved
}
export DEBIAN_FRONTEND=noninteractive
# Minimal images exclude docs/man pages through dpkg configuration. Include
# only this package's documentation for this invocation, then verify the full
# payload. Do not change the image's or the host's persistent dpkg policy.
apt=(apt-get -o 'Dpkg::Options::=--path-include=/usr/share/doc/raquet/*'
     -o 'Dpkg::Options::=--path-include=/usr/share/man/man1/raquet.1.gz')
apt-get update
"${apt[@]}" install -y --no-install-recommends "$initial"
installed "$first_version"
# Run the real installed executable as an ordinary user, with default system
# CA discovery for HTTP. The TLS-negative tests still use explicit fake roots.
runuser -u nobody -- env RAQUET_TEST_BINARY=/usr/bin/raquet RAQUET_TEST_SYSTEM_TRUST=1 \
  "$smoke/terminal-tests" --test-threads=2
"${apt[@]}" install -y --no-install-recommends --reinstall "$initial"
installed "$first_version"
"${apt[@]}" install -y --no-install-recommends "$upgrade"
installed "$next_version"
runuser -u nobody -- env RAQUET_TEST_BINARY=/usr/bin/raquet RAQUET_TEST_SYSTEM_TRUST=1 \
  "$smoke/terminal-tests" --test-threads=2
"${apt[@]}" remove -y raquet
[[ ! -e /usr/bin/raquet && ! -e /usr/share/doc/raquet && ! -e /usr/share/man/man1/raquet.1.gz ]]
preserved
"${apt[@]}" install -y --no-install-recommends "$initial"
installed "$first_version"
"${apt[@]}" purge -y raquet
[[ ! -e /usr/bin/raquet && ! -e /usr/share/doc/raquet && ! -e /usr/share/man/man1/raquet.1.gz ]]
preserved
printf 'DEBIAN_PACKAGE_LIFECYCLE_PASSED %s -> %s\n' "$first_version" "$next_version"
