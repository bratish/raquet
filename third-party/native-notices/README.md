# Native and runtime notice supplement

These are original upstream notice files for components used or reviewed while
preparing Raquet 0.2.0. Raquet's own MIT licence does not replace their terms.
Files are preserved byte-for-byte; [manifest.json](manifest.json) records their
sources and SHA-256 hashes. This supplement is not the complete third-party
inventory, a legal clearance, or proof of the compiler used for a particular binary.

## Contents

| Files | Scope |
| --- | --- |
| `aws-lc-rs/LICENSE` | aws-lc-rs 1.18.1's composite Apache/ISC notice. |
| `aws-lc-sys/` | aws-lc-sys 0.45.0's packaged and vendored AWS-LC notices, plus Fiat's nested licence. Component-specific attributions and alternatives are retained. |
| `yaml/` | serde_norway 0.9.42 and unsafe-libyaml-norway 0.2.15 licence files, plus the original libyaml licence from the exact source revision named by the translation. |
| `musl-1.2.5/COPYRIGHT` | Upstream musl's overall licence, contributor list and description of per-file exceptions. This file refers to additional terms in upstream source files; it does not replace those terms. |
| `musl-1.2.5/*.diff` | Original additional musl patches carried by Rust 1.99.1 and 1.100.0, including their authored commit headers and explanations. |
| `rust/` | Original standard-library copyright reports from the Rust 1.94.0, 1.99.0, 1.99.1 and 1.100.0 distributions used during qualification, and Rust's MIT licence. The reports include their original third-party text and attribution. |

The YAML translation identifies original libyaml revision
[`2c891fc7a770e8ba2fec34fc6b545c672beb37e6`](https://github.com/yaml/libyaml/tree/2c891fc7a770e8ba2fec34fc6b545c672beb37e6).
Its original notice includes the Ingy döt Net and Kirill Simonov attributions;
the Rust crate's short licence file alone does not contain those lines.

Rust standard-library reports cover more platforms/components than one Raquet
binary necessarily contains. Earlier qualification used Rust 1.94.0/1.99.0;
the November 10 hosted candidate used Rust 1.99.1 and the November 18 candidate
used Rust 1.100.0 on both targets. The 1.99.1 report is byte-identical to 1.99.0;
the 1.100.0 report differs. Each is retained under its own distribution identity. Including
them does not establish compatibility with another compiler version or cover
every separately linked native object. A new compiler needs a fresh review.

The inspected Rust 1.94.0 Linux link command selects the toolchain's self-contained
runtime directory. The [pinned Rust build recipe](https://github.com/rust-lang/rust/blob/4a4ef493e3a1488c6e321570238084b38948f6db/src/ci/docker/scripts/musl.sh)
uses musl 1.2.5 with two iconv security patches. This is distinct from simply
assuming that the host's `musl-tools` version identifies the linked libc.

The [Rust 1.99.1 recipe](https://github.com/rust-lang/rust/blob/58cf8f9c35b355199727627d07ae34a4e2846d67/src/ci/docker/scripts/musl.sh)
retains those patches and adds CVE-2026-6042 (GB18030 conversion) and
CVE-2026-40200 (three qsort fixes). Their original patch files are included here.
Inspection found no added or removed licence/copyright comments; existing
musl per-file terms remain in the wider collection. This source comparison is
not an independent rebuild or vulnerability assessment of the Rust toolchain.

The [Rust 1.100.0 recipe](https://github.com/rust-lang/rust/blob/0ef1bc386059596dada8fb65b50425aab2ea637a/src/ci/docker/scripts/musl.sh)
adds CVE-2026-107891 checks for integer overflow and input size in regular-expression
compilation. Its original patch is also included. All five recipe patches apply
to the checked musl 1.2.5 source without changing the selected notice comments.
This describes the source recipe, not an independent attestation of the compiler binary.

## Distribution and review

This directory accompanies public source, Cargo source packages and both binary
archives. Debian installs it under `/usr/share/doc/raquet/third-party/`; Homebrew
installs the `third-party` directory as documentation. If a system removes
documentation, obtain these files from the matching source or binary archive.

The packagers require all listed files, verify their hashes and reject lockfile
drift. Those checks protect the payload from omissions; they do not establish
complete attribution. The [dependency/runtime collection](../notices/README.md)
now adds the wider Cargo notices, inherited Objective-C text, musl per-file
comments and compiler-builtins/unwind/startup notices. Notice sufficiency and
the SDK caveat still require a release-owner disposition; the final compiler
must match reviewed provenance. Do not publish an unfinished candidate merely
because the payload passes validation.

The separate [option-ext source bundle](../README.md) remains available under
MPL-2.0. It is not replaced by these notices.
