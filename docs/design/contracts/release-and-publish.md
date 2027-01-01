# Release and publish — the four-layer model

Where publishing actually happens, and why the marketplace credentials are
Environment secrets reachable only by a protected, manually-approved job
rather than plain repository secrets available to every workflow run.

## Invariant

**A publish secret used in a workflow must be a GitHub *Environment*
secret on a protected, manually-approved Environment — never a plain
repo/org secret available to every workflow run.**

VS Code, Open VSX, and JetBrains publish *from CI*; Zed publishes from
the maintainer's laptop (no token — it opens a PR).  Sublime Text has no
publish step at all: Package Control's channel entry resolves the
`LSP-Tcl.sublime-package` asset attached to each stable GitHub Release,
so the tagged CI run *is* the publish.  A marketplace token may live
in CI only when, stored as an Environment secret, it is reachable solely
by the one job that targets that Environment — which has a required
reviewer and a `v*`-tag-only deployment policy, so it pauses for human
approval and cannot run on a non-tag ref.

This is enforced by:

* Every `secrets.*` reference in `.github/workflows/` appearing only
  inside a job that declares a protected `environment:` (a required
  reviewer + a `v*`-tag-only deployment policy).  A `secrets.*` use in a
  job with no such `environment:` violates the contract.
* The publish secret being an **Environment** secret (e.g. `VSCE_PAT` on
  `marketplace-vscode`, `OVSX_PAT` on `marketplace-openvsx`, `JETBRAINS_TOKEN`
  on `marketplace-jetbrains`), not a repository or organisation secret.
* The secret being scoped to the publish step's `env:` only, so
  freshly-fetched code earlier in the job never runs with it in scope.
* The published bytes being the exact artefact attached to the GitHub
  Release (checksum-verified against the cosign-signed `SHA256SUMS`),
  not a fresh rebuild.

CI still does plenty besides publishing: it builds release artefacts,
attests them with sigstore (using GitHub's built-in OIDC — no token),
generates SBOMs, and attaches everything to a GitHub Release.  The
publish jobs then push those same signed artefacts to the marketplaces
behind the approval gate.

The tag-triggered test surface may carry forward a recent proof from the
release PR when the exact-SHA push proof is not yet available. This is a
fail-closed content-identity check: GitHub must report exactly one merged PR
onto `rust` for the tag commit, the PR head and tag commit must have identical
Git trees, and that PR's successful CI run must be newer than 24 hours. Any
ambiguous association, changed tree, stale result, or local/API/schema/network
failure runs the complete test surface. `cargo-deny` remains unconditional so
new advisories are audited at every release point.

## The four layers

```
┌─ Developer entry points ─────────────────────────────────────┐
│ Makefile                                                     │
│   - file-dep-driven gates and artefact builds                │
│   - composes cargo + scripts/* into named, dep-aware targets │
└─────────────┬────────────────────────────────────────────────┘
              ↓ invokes
┌─ Build / codegen / check / release helpers ──────────────────┐
│ cargo (native binaries) + cargo xtask (codegen/check gates)  │
│   + scripts/<purpose>/*.sh                                   │
│   - cargo build -p {tcl-cli,tcl-lsp-server,tcl-mcp}   │
│   - cargo xtask gen-editor-settings / gen-editor-catalogs /  │
│                 diag-tables / kcs-index-links                │
│   - capture/    tcltest bytecode + result capture            │
│   - release/    tag.sh, publish_*.sh, jetbrains_token.sh, …  │
│   - install/    install.sh, hooks.sh                         │
└─────────────┬────────────────────────────────────────────────┘
              ↓ invoked by both
┌─ CI ─────────────────────────────────────────────────────────┐
│ .github/workflows/*.yml                                      │
│   - rust-check worker + pr-gate required aggregate on PRs    │
│   - test-ext   VS Code extension tests (PRs, pushes, tags)   │
│   - create-release  + build-vsix + native build matrix       │
│     (tcl / f5-query / tcl-lsp-server / tcl-mcp, cross-matrix) │
│     + build-claude-skills + build-jetbrains + build-sublime  │
│     + build-zed + publish-checksums       — tag-only         │
│   - publish-vsix-marketplace + publish-vsix-openvsx +        │
│     publish-jetbrains-marketplace publish from CI            │
│     behind a protected Environment                           │
└─────────────┬────────────────────────────────────────────────┘
              ↓ produces signed artefacts that
┌─ Publishing ─────────────────────────────────────────────────┐
│ CI (behind a protected, approval-gated Environment):         │
│   - VS Code   → secrets.VSCE_PAT      on marketplace-vscode  │
│   - Open VSX  → secrets.OVSX_PAT      on marketplace-openvsx │
│   - JetBrains → secrets.JETBRAINS_TOKEN on marketplace-jetbrains │
│ Laptop (no token needed):                                    │
│   - make publish-zed     → open a PR on zed-industries       │
│ Nothing to run for Sublime: Package Control reads the        │
│   release asset (editors/sublime-text/SUBMITTING.md)         │
│ make publish-vsix / publish-openvsx / publish-jetbrains      │
│ remain laptop fallbacks                                      │
└──────────────────────────────────────────────────────────────┘
```

Each layer does one job:

| Layer | Tool | Owns | Does NOT own |
|---|---|---|---|
| Entry points | `make` | Gates, composed builds, file-dep tracking | Long-form logic |
| Helpers | `cargo` / `cargo xtask` / `scripts/<purpose>/` | Native binary builds, codegen, parity checks, captures, release/publish actions | Anything `make` can express as a one-liner |
| CI | `.github/workflows/` | PR gate, tag-triggered artefact build + sign + upload to GH Release | Marketplace credentials, duplicate per-profile recipes |
| Publishing | `make publish-* → scripts/release/*.sh` | Marketplace pushes from the laptop | Anything CI could do without a token |

## The end-to-end flow

A release rolls out from a single annotated tag; VS Code, Open VSX, and
JetBrains publish from CI behind the approval gate, and only Zed runs
from the laptop:

```
1. make publish-verify          # checks that local credentials + tools are ready
2. make release-zed-version V=X.Y.Z
                                # commit extension.toml before a stable release;
                                # pre-release preparation does this automatically
3. make release-tag V=X.Y.Z     # validates the Zed version, then creates + pushes the tag
4. wait for ci.yml on refs/tags/vX.Y.Z; it builds + signs + attaches every
   artefact to the GitHub Release, then PAUSES the publish-vsix-marketplace,
   publish-vsix-openvsx, and publish-jetbrains-marketplace jobs for approval
   — approve the marketplace-vscode, marketplace-openvsx, and
   marketplace-jetbrains deployments when prompted
5. make publish-zed             # local; Zed only (no token)
   # Sublime needs nothing: Package Control serves the release asset
```

`make publish-flow` prints this cheat-sheet on demand so a tired
maintainer doesn't have to remember the sequence.  `make publish-vsix` /
`make publish-openvsx` / `make publish-jetbrains` remain laptop fallbacks if
a CI publish job fails.

### Native build overlap and release gating

For a tag, `build-server-matrix` is a read-only producer of short-lived
workflow artefacts. It starts after `channel`, while the validation jobs and
`create-release` run in parallel. Its platform and program axes run each of
the four shipping Cargo roots on a separate runner. This removes the serial
four-build critical path without Cargo unioning one program's dependency
features into another program's release bytes. The producer has only
`contents: read` permission and no `environment`, `secrets.*`, release upload,
or OIDC step, so its workflow artefacts cannot become release assets on their
own. Cargo registry downloads may be cached, but compiled target directories
are not: host build scripts cannot safely cross into the UBI 8 environment or
between platform legs without weakening the release's glibc contract.

A branch `workflow_dispatch` may opt into `native_release_build_proof`. It
runs that same read-only matrix with a synthetic development version so every
target's build timing and each architecture-matched binary's reported version
can be validated before the next tag. Its Windows x64 `tcl` leg also runs the
`file_commands` tests of `tclvm` and of the standalone runtime, after the
upload: they copy, rename, delete and date directories and read-only files,
and no other job runs them on Windows. A tag skips that step. A fixed proof-or-ordinary discriminator
precedes the ref in its concurrency group, so arbitrary branch names cannot
make ordinary branch CI and the proof cancel each other. Every release,
portability, packaging, checksum, cleanup, and marketplace consumer remains
`v*`-gated, so proof artifacts expire after one day and cannot publish.
On a tag, the proof input does not select that distinct group: a dispatched tag
retains the normal tag concurrency and publishing semantics described above.

The release graph keeps the handoff explicit: `linux-release-portability`
waits for both `create-release` and the matrix; `publish-native-binaries`,
`build-vsix`, `build-jetbrains`, and `build-sublime` retain their
`create-release` and portability dependencies (with the package-specific test
jobs also listed). The checksum and marketplace jobs consume only those
validated release-producing jobs. This lets expensive cross-compilation hide
under validation without allowing a native byte or derived package to publish
before the release object, required tests, and Linux portability checks exist.

The matrix artefacts use `retention-days: 1`: that bounds storage and is safe
for the normal same-run handoff, but it is not a recovery store. A tag run
whose validation or portability fan-in remains paused for more than a day can
lose its producer artifacts; rerun the tag workflow to rebuild them rather
than weakening the downstream `needs` lists. Keeping the matrix independent
also means it may finish before `create-release`; no producer artifact is
attached to a Release until a consumer with the explicit release and
validation dependencies runs.

## Linux release portability is an ABI-floor contract

The published Linux targets remain the standard GNU triples:
`x86_64-unknown-linux-gnu`, `aarch64-unknown-linux-gnu`, and
`riscv64gc-unknown-linux-gnu`. Release CI does not inherit the libc of the
newest general-purpose runner:

- x86_64 and aarch64 build natively inside the architecture-matched UBI 8
  image, pinned by digest ([release-inputs.md](release-inputs.md)), and may
  reference no symbol newer than `GLIBC_2.28`;
- RISC-V cross-builds on Ubuntu 22.04 with its packaged glibc 2.35 sysroot and
  may reference no symbol newer than `GLIBC_2.35`. EL8 had no RISC-V release,
  so imposing its x86/aarch64 floor there would add a custom sysroot without
  serving a supported distribution.

All three use the Rust release pinned in `scripts/release/build-inputs.env`
and ordinary GCC/binutils. There is no Zig toolchain or bundled libc. At
runtime the binaries use the host's maintained
glibc, so distro security updates apply without a tcl-lsp rebuild. Alpine and
other non-glibc systems are not native-binary targets; their packagers can build
from source, and the separately published WASI server remains available to
hosts that choose a WebAssembly runtime.

`scripts/verify-glibc-baseline.sh` inspects the selected program's versioned
ELF imports in each Linux matrix leg, then all four programs again after
artifact fan-in.
`scripts/test-linux-distro-compat.sh` then completes an LSP initialize exchange
with the exact x86_64 release server in a compact matrix spanning Ubuntu,
Debian, EL8/Oracle, Amazon Linux, openSUSE, Fedora, and Arch. The tag-only
`linux-release-portability` job gates native publication and every editor
package that embeds or downloads those binaries.

The libc choice has no effect on WebAssembly. `lsp-server-wasi`, the browser
server, the compiler/runtime WASM builds, and their Rust target libraries do
not link a host libc. Their artifacts and tests remain separate CI jobs; the
universal VSIX continues to receive its WASI module from `lsp-server-wasi`
rather than from a Linux build leg.

**Failure mode — a red `build-vsix` ancestor leaves a half-populated
Release.**  `build-vsix` needs `lsp-server-wasi` (the universal package's
`server/wasm/` module), `test-ext`, and `test-ext-web`, and
`publish-checksums` needs `build-vsix`.  So when any of those goes red on a
tag, the Release still gets the native binaries (`publish-native-binaries`)
and the editor packages (JetBrains, Sublime, Zed, the Claude skills), but no
`.vsix` and — because the sums are computed over whatever is attached, once —
no `SHA256SUMS` or its cosign bundle.  `install.sh` aborts on a missing
`SHA256SUMS` rather than installing unverified artefacts, so it cannot install
*that tag* until the run is fixed and re-run — not even the native binaries
that did attach (`TCL_LSP_NO_VERIFY=1` is the documented escape hatch, and is not one
to recommend).  Fix forward and re-run the failed jobs on the same tag; the
assets that already uploaded are overwritten in place.

## Third-party notices go with every program

[`THIRD-PARTY-NOTICES.txt`](../../../THIRD-PARTY-NOTICES.txt) has the copyright
notices and licence terms of all that we bundle: parts of Tcl and Tcllib, the
Rust crates, the npm packages, Mermaid, and the trust-store data. Their licences
ask that the texts go with every copy, so:

- each VSIX, the JetBrains plugin, the Zed extension and the skills archive have
  the file in their top directory, the container images in
  `/usr/share/doc/tcl-lsp/`, and the web pages beside their `.wasm` files;
- `tcl licences`, `tcl-mcp --licences` and `tcl-lsp-server --licences` print
  it, because those programs are also released without a package.

`scripts/release/third_party_notices.py` generates the file. Run it after you
change a dependency or one of the parts:

| Part | Where its text comes from | What to do for a new one |
|---|---|---|
| Tcl, Tcllib | every `vendor/tcl_*` directory, and the sources in `DERIVED` | put a `license.terms` in the directory, or add the source to `DERIVED` |
| Crates | the sources of the crates in the lock files | nothing; for a new program, add it to `SHIPPED_CRATES` |
| npm packages, Mermaid | `licences/web-packages.json` | run the script with `--web`, which needs `npm`; for a new direct one, add it to `SHIPPED_WEB` first |
| Data, and parts whose package has no licence text | the files in `KEPT` | put the text of its repository into `licences/`, with its address, and add it to `KEPT` |

The file names no versions, so most updates of a dependency don't change it.
`make xtask-third-party-notices` fails for a stale file, a part without a text,
and a licence file in the repository that no list names.

The packaging targets run the same script with `--packages`. It looks for
compiled code and Tcl's data in the finished file, and fails if there is some
but not the notices.

We ship Mermaid's small build, `@mermaid-js/tiny`, because the full one contains
ELK, which is under EPL-2.0 or GPL-3.0-or-later. Both checks fail for a package
in `REFUSED`, so a return to the full build doesn't go unnoticed. The small
build has no mindmaps, architecture diagrams or KaTeX formulas, and its layout
without ELK is the one we set, `layered`; its default, `dagre`, turns a lone
subgraph of a `TD` flowchart to the side.

## The pre-release sequence is a program, not a procedure

Step 2 above is the *primitive*.  The `rust` line has work that must happen
before it — the release-notes performance graphs — and
`scripts/release/rust_release.sh` drives all of it:

```
scripts/release/rust_release.sh next patch      # -> the next version
scripts/release/rust_release.sh prepare X.Y.Z   # everything before the tag
#   ...open + merge the notes PR against `rust`, pull, then:
scripts/release/rust_release.sh tag X.Y.Z       # verify, then tag.sh
```

| Step | Script | Produces |
|---|---|---|
| `preflight` | `rust_release.sh` | nothing — asserts branch, clean tree, free tag, ordering, channel |
| `perf` | `perf_release.sh` → `scripts/perf/` | `results/X.Y.Z.json`, the `MANIFEST.toml` entry, re-rendered `graphs/` |
| `notes` | `perf_notes.py` | the `## Performance…` section of `RELEASE_NOTES.md` |
| `verify` | `rust_release.sh` | nothing — re-renders the graphs and diffs them against the committed ones |
| `tag` | `rust_release.sh` → `tag.sh` | the annotated tag, which triggers everything above |

The invariant `verify` enforces: **`scripts/perf/graphs/` must be exactly
what `scripts/perf/results/` renders to with the release highlighted.**
`report.py` is byte-deterministic, so re-rendering and diffing is a real
check rather than an approximation, and it runs again inside `tag` — a
graph set that has drifted from its inputs cannot reach a release.

Two things this deliberately leaves to a human: the prose changelog
(a judgement, not a derivation) and pushing the notes branch / opening
the PR (`prepare` stops at a local commit and prints both commands,
the same way `publish_zed.sh` stops before touching an external repo).

The measurement host matters.  `scripts/perf/README.md` documents that CI
and macOS take different code paths, so the *committed* result — taken
wherever the maintainer ran `prepare` — is the release record.
`perf.yml` still benchmarks the tag on its own runner for the trend line,
but renders and attaches the committed result when there is one.

The publish-verify step (`scripts/release/publish_verify.sh`) checks every
publish credential and tool non-destructively — it never ships anything.  Designed for a quick pre-flight check the week
before a planned release.

## Stable vs pre-release channels (odd/even-minor)

All active releases are cut from `rust`; the **tag alone** decides the
publication channel. The former Python line is preserved, read-only, on
`legacy-py` and is not a release source:

| Line | Tags | Cut from | GitHub Release | VS Code Marketplace | Open VSX | JetBrains Marketplace |
|---|---|---|---|---|---|---|
| **Stable** (default) | `v2.2.0`, … (even 2.x minor) | `rust` | normal / `latest` | normal channel | normal channel | Stable channel |
| **Pre-release** ("for the brave") | `v2.1.x` (odd 2.x minor) | `rust` | `--prerelease` (never `latest`) | `--pre-release` channel | `--pre-release` channel | `eap` channel |

This is the VS Code Marketplace
[odd/even-minor convention](https://code.visualstudio.com/api/working-with-extensions/publishing-extension#prerelease-extensions):
from major 2 onward an **odd** minor is a pre-release and an **even**
minor is stable.  The line ships stable on `2.2.x` and cuts pre-releases on
the odd minor below it.  The 1.x line predates the convention and is frozen on
`legacy-py`; it is not tagged again. Open VSX reads the same
pre-release channel from the VSIX manifest
(`Microsoft.VisualStudio.Code.PreRelease`) that `vsce package` bakes in
at build time — `ovsx publish` ignores `--pre-release` for an
already-packaged VSIX, so the channel is decided once, at package time,
not separately at each publish step.

**`scripts/release/prerelease.sh X.Y.Z` is the single source of truth.**
It prints `true`/`false`, and every pre-release switch reads it so CI,
the Makefile, and `tag.sh` can never disagree:

* `tag.sh` expects every active tag to be cut from `rust` (override with
  `ALLOW_NON_RUST_RELEASE=1`); odd/even minor parity selects only the channel.
* the `create-release` CI job adds `--prerelease` to `gh release create`.
* the `publish-vsix-marketplace` CI job (and the laptop `make publish-vsix`)
  add `--pre-release` to `vsce publish` for odd-minor 2.x tags.
* `make package-vsix` (invoked by both `build-vsix` in CI and the laptop
  `publish-vsix`/`publish-openvsx` targets) adds `--pre-release` to `vsce
  package` for odd-minor 2.x tags, baking the channel into the VSIX
  manifest.  `publish-vsix-openvsx` (and `make publish-openvsx`) then
  publish that same manifest unchanged — `ovsx publish` has no separate
  channel switch of its own for a prepackaged VSIX, so
  `scripts/release/ovsx_publish.sh` does not read `prerelease.sh` at all.
* the `publish-jetbrains-marketplace` CI job sets `JETBRAINS_CHANNEL=eap`
  for odd-minor 2.x tags, so pre-release plugins land on the JetBrains
  `eap` channel instead of the default Stable channel.

No source-file edits or per-version config are needed: tag `v2.1.0`
from `rust`, and the whole pipeline routes it to the pre-release
channel automatically.

## Marketplace credential table

VS Code, Open VSX, and JetBrains publish from CI using an **Environment**
secret on a protected, approval-gated Environment.  Sublime and Zed need
no token.  The laptop publish targets remain as fallbacks.

| Marketplace | Primary path | Credential | Fallback |
|---|---|---|---|
| VS Code Marketplace | CI job `publish-vsix-marketplace` | `secrets.VSCE_PAT` (Environment secret on `marketplace-vscode`) | `make publish-vsix` (keyless `az login`, or local `VSCE_PAT`) |
| Open VSX | CI job `publish-vsix-openvsx` | `secrets.OVSX_PAT` (Environment secret on `marketplace-openvsx`) | `make publish-openvsx` (local `OVSX_PAT` — no keyless path) |
| JetBrains Marketplace | CI job `publish-jetbrains-marketplace` | `secrets.JETBRAINS_TOKEN` (Environment secret on `marketplace-jetbrains`) | `make publish-jetbrains` (token via Keychain / `jetbrains_token.sh`) |
| Package Control (Sublime) | the tagged CI run — `build-sublime` attaches `LSP-Tcl.sublime-package` to the Release, which the SublimeLSP repository entry resolves | none | — |
| Zed Extensions | `make publish-zed` (laptop) | none — opens a local PR branch | — |
| Container images (ghcr.io) | CI job `publish-container-images` | the job's own `github.token`, behind the `container-registry` Environment | `scripts/release/container_images.sh push` |

Zed validates an accepted license at the extension path named by the central
registry entry. Accordingly, `editors/zed/LICENSE` licenses only the Zed
extension under GPL-3.0-or-later; the downloaded language server and the rest
of this repository remain AGPL-3.0-or-later.

All three CI publish jobs target a protected Environment (required reviewer +
`v*`-tag-only deployment policy), so they pause for manual approval and
the secret is reachable by no other job.

## What CI may do

* Build every release artefact: the native binaries (`tcl`, `f5-query`,
  `tcl-lsp-server`, `tcl-mcp`) via the architecture-specific glibc ABI-floor
  jobs described above,
  plus `make build-editor-jetbrains` / `make build-editor-sublime` /
  `make build-editor-zed` / `make package-vsix-all` and
  the Claude-skills zip. The VS Code artefact is seven VSIX packages: one
  untargeted universal package bundling every native `tcl-lsp-server`
  binary **plus the WASI module** under `server/wasm/` (the Marketplace's
  fallback for riscv64 Linux and for any architecture with no prebuilt
  binary at all, and the artefact for a manual side-load), plus six
  platform-targeted packages built with `vsce package --target <platform>`,
  each bundling only its own binary and deliberately NOT the WASI
  module. `make verify-vsix` asserts both halves of that split.
  `make package-vsix-all` builds the shared Spec Studio and browser
  language-server payload once before staging all seven packages. Every
  package rechecks a manifest covering that payload, `extension.browser.js`,
  the browser spec-pack inputs, and their source inputs; archive parity then
  compares the shared Studio/browser/spec payload across all seven packages
  before release signing. The prepared path is scoped to one temporary
  session, so it cannot be used to package stale web output directly. The
  public all-variant target exposes the Studio, browser-server, and extension
  builders to its parent Make graph before entering the locked packaging
  session. Parallel `release`, `build-editors`, and `publish-all` invocations
  therefore share those builders instead of racing a second process against
  the Studio output directory. The package lock records its PID, host, and
  start time under
  `build/stamps/vsix-package.lock/owner`; normal shell exit removes it. After
  a hard interruption, inspect that owner and remove only its owner file and
  now-empty lock directory once the recorded process is confirmed dead.
  The bare `tcl-lsp-server-wasi.wasm` is also attached to the Release as a
  signed asset, so a non-VS-Code editor can run it under `wasmtime`; see
  [`../rust/lsp-runtime-and-transports.md`](../rust/lsp-runtime-and-transports.md)
  Part 6. The JetBrains artefact is one universal plugin bundling every
  native `tcl-lsp-server` binary except riscv64 Linux (no official
  JetBrains IDE build targets it), since JetBrains Marketplace has no
  per-platform equivalent of vsce's `--target` yet.
* Sign every artefact with sigstore (OIDC + `github.token` — no
  configured secrets).
* Generate SBOMs (`anchore/sbom-action`).
* Attach everything to a GitHub Release with `gh release upload`
  (uses `github.token`).
* Verify checksums with cosign keyless OIDC signing.
* Publish VS Code / Open VSX / JetBrains to their marketplaces — but
  **only** from a job that targets a protected, approval-gated Environment,
  using that Environment's secret, publishing the Release's
  checksum-verified artefact.  Open VSX accepts the same seven VSIX
  packages `vsce` publishes, so `publish-vsix-openvsx` reuses them
  unchanged — no separate build.
* Push the container images to ghcr.io, from the protected
  `container-registry` Environment only, and only while the repository
  variable `PUBLISH_CONTAINER_IMAGES` is `true`.  The images hold the
  Release's checksum-verified Linux binaries, not a rebuild; what goes in them
  is in [release-inputs.md](release-inputs.md).

## What CI may NOT do

* Reference a marketplace `secrets.*` from a job that does **not** declare
  a protected `environment:` (required reviewer + `v*`-tag-only policy).
* Store a publish token as a plain **repository** or **organisation**
  secret (available to every workflow), rather than an Environment secret.
* Publish Zed (it opens a PR — laptop-only).
* Replicate logic that lives in `scripts/release/`.  CI is allowed
  to *invoke* `scripts/release/*.sh`, but not duplicate its body.

Changing which marketplaces publish from CI, or how their secrets are
stored, is a design conversation: it requires updating this contract and
`AGENTS.md` together.

## File-path anchors

- [`Makefile`](../../../Makefile) — `publish-vsix`, `publish-vsix-targets`,
  `publish-openvsx`, `publish-openvsx-targets`, `publish-jetbrains`,
  `publish-zed`, `publish-all`, `publish-verify`,
  `publish-flow`, `release-tag`, and the pre-release sequence
  `release-zed-version`, `release-perf`, `release-notes-perf`, `release-verify`,
  `release-prepare`, `release-rust-tag`.
- [`scripts/release/rust_release.sh`](../../../scripts/release/rust_release.sh) —
  the release driver (`next` / `preflight` / `perf` / `notes` / `verify` /
  `prepare` / `tag`).
- [`scripts/release/zed_version.sh`](../../../scripts/release/zed_version.sh) —
  the shared Zed manifest setter/checker used by preparation, builds, and the
  final tag guard.
- [`scripts/release/perf_release.sh`](../../../scripts/release/perf_release.sh)
  and [`scripts/release/perf_notes.py`](../../../scripts/release/perf_notes.py) —
  the release-notes performance graphs and the section that embeds them.
- [`.github/workflows/perf.yml`](../../../.github/workflows/perf.yml) —
  benchmarks nightly, on release tags, and on manual dispatch; verifies graph
  drift on pull requests; attaches `perf-*.svg` / `perf-summary.md` to the
  GitHub Release, which is what the notes link to.
- [`.github/workflows/ci.yml`](../../../.github/workflows/ci.yml) —
  builds artefacts, attests them, attaches them to the Release, and runs
  the three marketplace publish jobs.  Every `secrets.*` reference sits in a
  job that declares a protected `environment:`.
- [`scripts/release/publish_jetbrains_upload.sh`](../../../scripts/release/publish_jetbrains_upload.sh) —
  uploads the released JetBrains `.zip` to the Marketplace REST API
  (invoked by the CI publish job; reuses `jetbrains_token.sh`).
- [`.github/actions/sign-and-upload/action.yml`](../../../.github/actions/sign-and-upload/action.yml) —
  the composite action for the CI build/sign tail (the only composite action
  in the tree).
- [`scripts/release/`](../../../scripts/release/) — every script that
  takes a marketplace credential or pushes to a marketplace.
- [`scripts/release/publish_verify.sh`](../../../scripts/release/publish_verify.sh) —
  pre-flight credential check.

## Test anchors

The invariant can be checked manually with the shell command below; CI
does not run this check. Every job that references a
marketplace `secrets.*` must declare a protected `environment:` inside
that same job block:

```bash
for job in publish-vsix-marketplace publish-vsix-openvsx publish-jetbrains-marketplace; do
  block=$(awk -v job="  $job:" '
    $0 == job { found=1 }
    found && /^  [a-zA-Z-]+:$/ && $0 != job { exit }
    found { print }
  ' .github/workflows/ci.yml)
  echo "$block" | grep -q 'environment:' \
    && echo "ok: $job declares environment:" \
    || (echo "FAIL: $job has no environment: block" && exit 1)
done

# Zed is never published from CI:
! grep -rE "publish-zed" .github/workflows/ \
  || (echo "FAIL: Zed must publish from the laptop" && exit 1)

# The Sublime package Package Control resolves must stay binary-free and
# platform-independent: one asset serves every platform.
! unzip -Z1 build/LSP-Tcl.sublime-package | grep -q "^server/" \
  || (echo "FAIL: Sublime package must not bundle a server" && exit 1)
```

## Discoverability

- [`AGENTS.md`](../../../AGENTS.md) "Build and release" — short reference
  to this contract.
- [`project-layout.md`](project-layout.md) — the Rust workspace crate
  layout that the build/CI structure mirrors.
- [`Makefile`](../../../Makefile) `publish-flow` target — prints
  the cheat-sheet on demand.
