# InkHub source release: build entry points

This guide accompanies the source-review candidate for 1.0.0. Clean validation
of the current candidate is pending. The engine and application results from
21 September 2026 below are historical evidence for an earlier RC source export.
The source archive contains the shared device software and build tooling; the
hosted storefront is maintained separately.

## Source layout

- `mainline/src/libra2-launcher2`: shared Rust workspace, including the platform
  SDK, launcher, reader, applications and vendored display alternative.
- `mainline/src/crengine-shim` and `mainline/src/crengine-rs`: reading engine
  patches, C++ interface and Rust bindings.
- `mainline/patches` and `br2-external`: Kobo kernel changes and root filesystem.
- `scripts/in-container`, `tools`, `lib` and `docker`: build and packaging tools.
- `mainline/localsend`: LocalSend core and its Apache-2.0 licence.

Keep the relative paths and internal links when extracting. The app crates
share the UI, fixtures and font directories through these links.

## Dependencies

Use the versions pinned in the lockfiles and `docker/Dockerfile`. The collected
dependency archives accompany the project source separately: Buildroot source
and legal-info, kernel source/configuration, reader source/dependency archives,
Cargo crate archives, KOReader/dependencies, audio dependencies and Debian
toolchain sources. The Cargo supplement supplies locked packages absent from
the original cache. Verify checksums before use.

The reader collection also includes `reader-font-fixtures.tar.gz`, with the
pinned font files and their licence notices, and `crengine-upstream.bundle`.
The bundle contains the public upstream engine commit required by its build
script. A fresh clone was verified in a network-disabled container:

```sh
git clone /absolute/path/to/crengine-upstream.bundle crengine-ng
git -C crengine-ng rev-parse HEAD
```

The expected commit is `ef51353d6afecc924b639ed9c8c57c5b5faa6e5d`.
For the engine build layout, place that checkout at
`/build/reader/src/crengine-ng` inside the build volume and extract the font
archive into `/build/reader`, producing its `fonts/` directory.

### Offline Rust dependencies

The `rust-vendor` directory contains Cargo-vendored dependencies for both
Rust workspaces, including their checksum files. It replaces the registry
index and crate cache for dependency resolution. With Rust and Python 3.11+
available, check a freshly extracted project using:

```sh
bash tools/release-source-resolve.sh "$PWD" /absolute/path/to/rust-vendor
```

This uses an empty temporary Cargo home and makes no network requests.
It resolves the full dependency graph without compiling any packages.
For the existing Docker build scripts, extract `rust-vendor` under
`source-deps/` in the project root and add this project configuration at
`.cargo/config.toml` (merge with an existing configuration if present):

```toml
[source.crates-io]
replace-with = "release-vendor"

[source.release-vendor]
directory = "/repo/source-deps/rust-vendor"
```

`/repo` is the project mount used by `lib/docker.sh`. This source configuration
is separate from the cross-compiler settings in the container's Cargo home.

The reMarkable builds use the device's existing vendor display libraries;
these libraries and device-specific waveforms are not supplied by this source
export. Obtain device-owned prerequisites through the model-specific tools.
Do not substitute another panel's waveform.

## Build entry points

Run from the project root with Docker available. The scripts document their
required caches and toolchain volumes and stop when prerequisites are missing.

The release's build environment is Linux ARM64 (including an ARM64 Docker VM
on Apple silicon). Paper Pure's scripts use the native ARM64 compiler for
their C helpers. An x86_64 machine can run the Linux installer but is not a
drop-in replacement for this firmware build environment.

Start with the pinned container and engine dependencies:

```sh
docker build --tag libra2-linux-build docker
bash fetch-sources.sh
bash mainline/build-crengine.sh
```

The first command builds the toolchain image. The second downloads and checks
the stock GPL source archives listed in `sources.lock`, then extracts them
into a case-sensitive Docker volume. The third creates both engine prefixes
used by the reMarkable and Kobo build scripts. These commands require network
access on the first run; source versions and archive checksums are pinned.
The separate dependency archives preserve the release inputs for inspection
and rebuilding if upstream hosting changes.

| Target | Entry points |
| --- | --- |
| Kobo Libra 2 | `mainline/build-launcher2.sh`, the reader/app scripts under `mainline`, then `mainline/mkp1.sh` |
| reMarkable 1 and 2 | `tools/remarkable-build.sh`, `tools/remarkable-startup-build.sh` |
| Paper Pure | `tools/paper-pure-session-build.sh`, `tools/paper-pure-reader-build.sh`, `tools/paper-pure-app-build.sh`, and the model's package/tool build scripts |
| Linux customer helper | `tools/remarkable-customer-linux-package.py --help` |

For example, build the shared reMarkable 1/2 payload with:

```sh
bash tools/remarkable-build.sh
bash tools/remarkable-startup-build.sh
```

Paper Pure then uses the native engine prefix prepared by the same engine
step. Build its session and reader with the two scripts listed above, and
pass explicit package names to its app builder, for example:

```sh
bash tools/paper-pure-session-build.sh
bash tools/paper-pure-reader-build.sh
bash tools/paper-pure-app-build.sh libra2-calculator libra2-localsend
```

Its package verifier takes the pinned minisign and libsodium archives from
the Buildroot download cache (`/dl/minisign` and `/dl/libsodium`). Copies are
included in the Buildroot source collection. GNU Chess 6.2.9 is supplied as
its own archive and is checked against `mainline/gnuchess.lock` by the build.
Device packaging additionally uses the power, package, curl and startup
helpers; these are separate targets rather than part of the Rust app build.

Kobo's system image also needs `out/rootfs.tar` from Buildroot and the modules
from `mainline/build.sh`, before `mainline/mkp1.sh` assembles its filesystem.
The filesystem alone is not an installation bundle. The installation kit
also includes the matching kernel, device tree and signed manifests. Keep
device-owned waveforms and stock recovery data on the device; they are not
part of the public source or generic release payload.

Source-only exports deliberately omit `.git`. For Kobo image assembly, supply
both recorded identity values with
`P1_BUILD_NUMBER="$build_number" P1_COMMIT="$source_commit" bash mainline/mkp1.sh --release`,
using the build number and source commit from the accompanying release record.
The build number must be a positive decimal integer without leading zeros;
the commit must be 7 to 64 lowercase hexadecimal characters, optionally ending
in `-dirty` for modified sources. Do not reuse an official clean identity for
modified sources. Missing, partial or invalid overrides stop before Docker
starts. Without overrides, a Git checkout still derives its build number from
the commit count and its revision from the short commit hash and tracked dirty
state. These overrides supply image metadata; they do not bypass the release
publisher's Git or signing safeguards.

The reMarkable scripts use the `fast` Cargo profile. Kobo's launcher script
selects it with `LIBRA2_BENCH=1`; otherwise that script selects `release`.
The scripts run in the local checkout; `tools/remote-build.sh` is optional
developer infrastructure and is not required to build on your own machine.

Release kits require signed manifests. InkHub's public verification key is
included; private signing keys are not. For independently signed builds, use
your own keys and configure the corresponding public verifier. Do not present
independent builds as official InkHub releases.

## Verification status

The earlier RC project archive resolved the launcher workspace's full graph
(688 packages, 26 workspace members) and the engine-binding workspace
(two packages, two members) using an empty Cargo home and a network-disabled
container. This verified offline dependency resolution from its supplied
vendored sources. That historical RC source export v4 also passed engine regression checks and
clean application compilation for ARMv7 and ARM64 in an isolated build volume
on 21 September 2026. Applications used offline locked Cargo dependencies.
The engine setup fetched its pinned upstream commit and font fixtures before
compilation. Clean validation of the current 1.0.0 candidate and complete
system-image validation remain pending. These historical checks do not establish
current-candidate validation or bit-for-bit binary reproducibility.

## Licences

Read `LICENSE`, `NOTICE` and each component's own licence. The UI Noto fonts
carry their copyright notices and SIL Open Font License in
`mainline/src/libra2-launcher2/libra2-ui/fonts/Noto-OFL.txt`; Symbols 2 and Droid
Sans Mono have separate notices beside them. The bold and italic UI font
variants adjust family/style metadata for the renderer; their glyph outlines
are unchanged, as documented in `ui/theme.slint`.
