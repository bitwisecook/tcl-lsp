# Release inputs, repeat builds, and container images

What a released native binary is built from, how to show that the same inputs
give the same bytes, and what the container images hold.

## Invariant

**A tag builds with reviewed inputs.** The Rust compiler is an exact release
and every build or base image is named by digest. Neither follows a moving
channel or image tag on the day of the release. Development and pull requests
stay on the floating `stable` channel of `rust-toolchain.toml`.

`scripts/dev/test-release-dependency-graph.sh` (in `make xtask-check`) enforces
the pins, the single Cargo call per program, and the gate on publishing images.

## The pins

| Input | Where | Pinned |
|---|---|---|
| Rust compiler and standard library | `scripts/release/build-inputs.env` | exact release |
| Crates | `Cargo.lock`, built with `--locked` | exact, with checksums |
| UBI 8 image (x86_64, aarch64) | `build-inputs.env` | digest |
| Ubuntu 22.04 image (riscv64) | `build-inputs.env` | digest |
| Ubuntu packages (riscv64 build, developer image) | `build-inputs.env` | archive snapshot date |
| Container base images | `packaging/container/Dockerfile` | digest |
| Nix packages and their Rust toolchain index | `flake.lock` | commit and content hash |
| BIG-IP sources in the Nix build | `rust/*.rev`, `packaging/nix/sources.json` | commit and content hash |
| UBI 8 C toolchain packages | the live EL8 repositories | **no**, recorded in the build log |
| Xcode and macOS SDK, MSVC | the hosted runner | **no** |

Red Hat publishes no dated snapshot of the UBI repositories. EL8 receives only
security and bug fixes there, but such an update to GCC or binutils can change
the C objects or the link, so an old release may stop matching a rebuild.

To move to a new compiler or image, change the value, run the *Repeat build*
workflow and the `native_release_build_proof` dispatch, and put the pins and
the evidence in one PR. Do it before the release, never while a tag is running.

## Paths stay out of the binaries

`CARGO_PROFILE_RELEASE_TRIM_PATHS=object` replaces the checkout, registry, and
sysroot paths that Rust would otherwise store in panic messages. It is set as an
environment variable, not in `Cargo.toml`, because Cargo before 1.101 rejects a
manifest that has the key.

The bundled C libraries (AWS-LC, *ring*, SQLite) store no absolute path.

The version stamp comes from `TCL_LSP_VERSION` and `GIT_HASH`, not from the
clock. No build script stores a date.

## Repeat builds

`scripts/release/check_repeat_build.sh PACKAGE BINARY TARGET` makes two fresh
checkouts in directories of different length, gives each its own Cargo home,
builds both, and compares the bytes. The *Repeat build* workflow
(`.github/workflows/repeat-build.yml`) runs it for x86_64 Linux, arm64 Linux,
and arm64 macOS. It is started by hand, because it costs two release builds for
each platform.

Measured on 31 December 2026 with Rust 1.101.0: two clean x86_64 Linux builds of
`tcl` were identical (SHA-256 `4050a547…4b97c09`). Without the path setting the
binary held 477 lines naming the Cargo home it was built in, so no two machines
could agree. No macOS result is recorded yet.

### Verify a published binary

On a machine of the binary's architecture, with Docker and rustup (Linux) or
the runner's Xcode version (macOS):

```sh
tag=v2.2.8
git clone --depth 1 --branch "$tag" https://github.com/bitwisecook/tcl-lsp && cd tcl-lsp
rustup toolchain install "$(sed -n 's/^RUSTUP_TOOLCHAIN=//p' scripts/release/build-inputs.env)"
curl -fLO "https://github.com/bitwisecook/tcl-lsp/releases/download/$tag/tcl-x86_64-unknown-linux-gnu"
TCL_LSP_VERSION=$tag scripts/release/check_repeat_build.sh \
    tcl-cli tcl x86_64-unknown-linux-gnu tcl-x86_64-unknown-linux-gnu
```

This works for releases made with the pins, so from 2.2.8. A mismatch is not
proof of tampering: compare the package versions in the two build logs first.
The signature and provenance checks in [SECURITY.md](../../../SECURITY.md) do
not depend on a rebuild.

## Container images

| Image | Contents | User |
|---|---|---|
| `tcl-lsp-cli` | `tcl` on Debian distroless (glibc, CA certificates): no shell, no package manager | 65532 |
| `tcl-lsp-dev` | Ubuntu 26.04 with Bash, Git, Make, curl, Tcl 8.6 and 9.0, Tcllib, `tcl`, `tcl-mcp`, `tcl-lsp-server` | `ubuntu` (1000) |

Both have `LICENSE` and `THIRD-PARTY-NOTICES.txt` in `/usr/share/doc/tcl-lsp/`.
`f5-query` is in neither: the BIG-IP tooling is released from its own
repositories.

`scripts/release/container_images.sh` builds them from release assets that
match `SHA256SUMS`; it compiles nothing. All layers carry the commit's time.
`scripts/release/test_container_images.sh` runs both without a network,
capabilities, or, for the CLI, a writable root.

- A pull request that changes the recipe builds and tests the images from the
  newest release's binaries (`container-images.yml`). It pushes nothing.
- A tag builds, tests, and pushes them for x86-64 and arm64 in
  `publish-container-images`, after the checksums are signed. Each image gets
  an SBOM and an attestation in the registry.
- The only tag is the version. There is no `latest`, so repeating an old
  release's job cannot move anyone to an older program.

Before the first publication, a maintainer creates the `container-registry`
Environment with a required reviewer and a `v*`-tag-only policy, and then sets
the repository variable `PUBLISH_CONTAINER_IMAGES` to `true`. In that order:
GitHub creates a missing Environment without any protection. After the first
push, set both packages to public in their settings.

## Nix packages

`flake.nix` builds `tcl`, `tcl-lsp-server`, `tcl-mcp`, and the VS Code
extension from source for x86-64 and arm64 Linux and arm64 macOS. The recipes
are in `packaging/nix/`. They repeat no pin that the repository already has:

- The compiler release and the path setting come from `build-inputs.env`.
- Crates and npm packages come from the lockfiles, `wasm-bindgen` at the
  version in the WASM crates' `Cargo.lock`, and Mermaid from the `Makefile`.
- The BIG-IP sources come from `rust/*.rev`. Nix also needs a content hash for
  each, kept in `packaging/nix/sources.json`. Nix's own git fetchers can't
  take these pins, because the repositories use SHA-256 commits.
- The extension is packaged by the `Makefile`'s own VSIX rule.

The C toolchain and glibc are Nix's, so these programs are not byte for byte
the published ones, and they run only where their Nix store paths exist.

When a pin moves:

| Change | Also run |
|---|---|
| A `rust/*.rev` file | `make update-nix-sources` (no Nix needed); `make xtask-check` fails without it |
| `RUSTUP_TOOLCHAIN` | `nix flake update rust-overlay` |
| `wasm-bindgen` in a lockfile | `nix flake update nixpkgs`, if `nix build .#vscode-extension` doesn't know the version |

Nix can't see tags, so the version is the one in `editors/zed/extension.toml`,
which each release sets before its tag, followed by the commit. A build of a
later commit therefore shows the last release's number with its own commit.

CI doesn't build the flake, so after such a change also run
`nix build .#default .#vscode-extension`. On four cores it takes over an hour;
with less than 16 GB of memory add `--max-jobs 1`.

## Related

- [release-and-publish.md](release-and-publish.md) — the release flow and its
  gates.
- [How to lint in a container](../../kcs/kcs-howto-lint-in-a-container.md)
- [How to install with Nix](../../kcs/kcs-howto-install-with-nix.md)
