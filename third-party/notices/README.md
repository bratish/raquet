# Dependency and runtime notices

[NOTICES.txt](NOTICES.txt) collects original licence files and attributed source
comments for all 228 packages in the reviewed macOS-arm64/Linux-musl Cargo graph
(including Raquet and build dependencies, excluding dev-only dependencies).
[manifest.json](manifest.json) records package versions, archive/file hashes,
runtime source identities and the notice bundle hash. The existing
[native supplement](../native-notices/README.md) and [MPL source](../README.md)
remain part of the distribution.

The OpenAPI reader's notices are in this collection. They include the inherited
Chen Yuheng and Ethiraric licence files from granit-parser, its modification
notice, and the WHATWG data licence shipped by encoding_rs.

The collection retains compound and alternative licence texts, source notices,
Unicode/data notices and the original inherited Objective-C MIT notice. Some
included components or source comments do not contribute to a particular binary.
Their inclusion is attribution, not a change to Raquet's own MIT licence, an
instruction to select every alternative licence, or a claim of legal clearance.

## Runtime sources

The runtime sections retain notices from musl 1.2.5, compiler-builtins/libm and
LLVM libunwind in the official Rust 1.94.0, 1.99.0, 1.99.1 and 1.100.0 source distributions,
and the exact LLVM compiler-rt revisions associated with the inspected Rust
1.94.0, 1.99.1 and 1.100.0 Linux startup recipes. Source-comment extraction supplements full original licence
files; it is not a substitute for reviewing the terms of a changed dependency.
The upstream source archives were checksum-verified, not independently rebuilt.

The Rust 1.99.1 compiler identifies source revision
`58cf8f9c35b355199727627d07ae34a4e2846d67`, whose LLVM gitlink is
`1b9c0d5ff9bbe7634aead059efe6b11a7eeba145`. Its compiler-builtins/libm,
libunwind and compiler-rt selected notice texts match the previously supplied
texts, even where implementation files changed. The manifest retains the new
source hashes rather than labeling older source bytes as current. The native
supplement supplies the exact standard-library report and two additional musl
patch files. Older originals remain for prior qualification provenance.

Rust 1.100.0 identifies source revision
`0ef1bc386059596dada8fb65b50425aab2ea637a` and LLVM gitlink
`0a5579eb649d3634a9c30ac873300cc2944fa070`. The selected compiler-builtins
notice texts are unchanged apart from source-path moves; libunwind and the
three retained compiler-rt files are byte-identical to the reviewed 1.99.1
inputs. The standard-library report does change, so the native supplement
includes the exact new report and the additional musl patch unchanged.

The fourteen runtime input records describe reviewed source material, not a binary
attestation. Match the compiler recorded by the build to these sources before
distribution; a future stable compiler requires another comparison even when
Cargo.lock has not changed.

## Objective-C provenance and review boundary

All six relevant locked crates already declare MIT as an available licence.
The Steven Sheldon MIT file was recovered from upstream revision
`757cd841d0293341dbefd9b99d7548dec244ffde`, immediately before commit
`cfb199226661ec6e4939fcd7cd7531b3c5453076` replaced it with a licensing
explanation. That change is an ancestor of all three locked release revisions.
The collection preserves this original notice, the later Mads Marquart MIT
notice, and the exact-release licensing explanation. No names or years were
invented and no pending relicensing proposal was applied.

This recovers missing text; it does not establish that the notices cover every
contributor or settle the upstream Apple-SDK-derived-code question. Those
questions require a release-owner disposition before macOS publication. The
final compiler/runtime identity must also match reviewed provenance. Neither a
passing text-inventory check nor this bundle alone approves publication.

These files accompany source/Cargo packages and binary archives. Debian places
them under `/usr/share/doc/raquet/third-party/notices/`; Homebrew installs the
`third-party` directory as documentation. Packagers reject missing/altered
payloads or a changed lockfile. Keep originals intact when updating dependencies.
