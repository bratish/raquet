# MPL source availability

The [dependency/runtime notice collection](notices/README.md) accompanies this
source bundle and the [native notice supplement](native-notices/README.md).

Raquet uses **option-ext 0.2.0**, licensed under the Mozilla Public License
2.0. Its unmodified source is supplied in [option-ext-0.2.0/](option-ext-0.2.0/),
along with the complete [MPL-2.0 licence](option-ext-0.2.0/LICENSE.txt).
Raquet's MIT licence does not replace that licence or limit your rights to
this source under the MPL.

This directory is included in the source repository, Cargo source package and
both binary archives. The Debian package installs it at
`/usr/share/doc/raquet/third-party/`. If your system strips documentation during
installation, obtain this directory from the corresponding binary archive or
source package instead.

## Use the source

The five supplied files are copied byte-for-byte from the published crate:
the original manifest, README, licence and both Rust source files. The manifest
keeps its published name, `Cargo.toml.orig`, so Cargo does not treat this
directory as a nested package and omit it from Raquet's source package.

To build or modify it, copy `option-ext-0.2.0/` to a writable directory outside
the Raquet checkout. In that copy, run:

```sh
cp Cargo.toml.orig Cargo.toml
cargo test --offline
```

This requires Rust and Cargo, but no other crates or network access. Do not
format or edit the bundled originals when working on Raquet; make changes in
your separate copy. Raquet still resolves its dependency through `Cargo.lock`,
not through this source copy.

## Provenance

The source comes from the [published 0.2.0 crate archive](https://static.crates.io/crates/option-ext/option-ext-0.2.0.crate),
whose SHA-256 matches Raquet's lockfile:

```text
04744f49eae99ab78e0d5c0b603ab218f515ea8cfe5a456d7629ad883a3b6e7d
```

The archive records upstream revision
[`272f22fc9ea1ac6b08f01704af52c4ac338df4e2`](https://github.com/soc/option-ext/tree/272f22fc9ea1ac6b08f01704af52c4ac338df4e2).
[option-ext-source.json](option-ext-source.json) records per-file SHA-256 hashes.
Cargo's generated normalized manifest and VCS metadata, and the upstream
development `.gitignore`, are omitted; none is needed to build the source.

This notice covers option-ext only. It is not a complete third-party licence
inventory for Raquet.

Additional original AWS-LC, YAML, musl and Rust runtime documents are supplied in
[native-notices/](native-notices/README.md), with their scope and remaining review
limits stated there.
