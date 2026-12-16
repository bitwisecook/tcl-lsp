# Classic Tk inventory, C237–C239

On `2ecf049ad`, the product regressions in `f9aa131d0` failed at W001 on `canvas rotate` and TK1003 on frame `-backgroundimage` under Tcl 9.1. On the candidate both regressions passed through the language server across the five Tcl profiles.

The fresh `e9b19f50e` candidate passed all 39 CLI and settled LSP pairs with the generated ledgers in the worktree. The ledgers were committed as `535232ef6`. The binaries recorded the source revision before that documentation-only commit. For each of the [inventory fixtures](../README.md#canvas-release-inventory), set the release in the file's dialect directive and run the CLI with `tcl_probe.py diag --require-fresh --show-suppressed`. Open the same source in the server and wait for settled diagnostics before querying hover and completion inside the method or option word. The themed-scale control applies from Tcl 8.5. [Product results](candidate-products.json)

- Tk 9.0–9.1 expose canvas `rotate` and `image` and menu `id`. Tk 8.6–9.1 expose canvas `imove`. Canvas `move` remains available throughout. The photo argument error on `canvas image` is E002 on the supported profiles.
- Frame `-backgroundimage` and `-tile` are available on 9.0–9.1, the three panedwindow proxy options from 8.5, and radiobutton `-offrelief` from 8.4. Earlier profiles emit W136 for the gated options and label their hover as unavailable.
- All 64 native controls matched using the eight Tcl pins and the built Tk libraries under a virtual X display. An additional canvas-to-photo control produced a 12 by 12 photo on Tk 9.0.4, 9.0.5 and 9.1.0, and frame `-bgimg` read back as the canonical background image with tiling enabled. [Native results](native-results.json)

`make codegen` completed and the SpecTcl reference test passed. Repacking the 25 checked-in SpecTcl goldens produced no drift. Pre-PR checks are in progress.

`make prep-pr` passed on `535232ef6`, including all 30 smoke tests. The candidate is published on `codex/2.2.8-09-1710` for the remaining local Rust checks.

After syncing `rust` at `32922c361`, `4bafe95b9` passed all 39 fresh inventory pairs and all eight #3038 class and alias pairs. `make prep-pr` passed with 30 smoke tests on that head, which is pushed to `codex/2.2.8-09-1710`.

[PR #3057](https://github.com/bitwisecook/tcl-lsp/pull/3057) opened at `f6f5b8d127dbc0d0deadce6cdb7103a2989eba30` after merging `df34b7b46` and regenerating the value-transfer ledger. Both local gates passed on that head, including all 30 prep-pr smoke tests. All 39 inventory CLI and settled LSP pairs and the eight #3038 class and alias pairs reproduced on those fresh binaries. [Inventory](pr-products.json) [Class and alias controls](pr-class-alias-products.json) [Binary digests](pr-products.sha256)

The earlier candidate passed all 1,489 registry tests and 10,719 compiler tests, with six existing compiler ignores. The combined four-crate run exceeded the Cloud disk limit while linking. It was replaced by one crate at a time after a clean build. The compiler WASM rerun used a writable cache. The LSP core suite passed all 3,752 tests and doctests across 42 targets on `f6f5b8d12`. The W140 merge `3cc1251de` overlaps the generated registry ledger. The candidate merged that revision at `046ea9c2a` and codegen confirmed both ledgers. The LSP server suite will run on the refreshed head. [LSP core test summary](pr-lsp-core-results.log)

Both local gates passed again at `046ea9c2a17921699998eb6210922c6f6f6c4880` with 30 smoke tests. All 47 fresh CLI and settled LSP pairs passed on the synced candidate. Codex review on this head reported no findings and no review threads. [Review](https://github.com/bitwisecook/tcl-lsp/pull/3057#issuecomment-7777857201) [CI](https://github.com/bitwisecook/tcl-lsp/actions/runs/49852501562) [Inventory](synced-pr-products.json) [Class and alias controls](synced-pr-class-alias-products.json) [Binary digests](synced-pr-products.sha256)

All eight required checks passed on `046ea9c2a` with 31 successful CI jobs and 15 skipped. PR #3057 merged at `566b5b4cfe50db76477145484420812affc4a0ad` with the same tree as the reviewed head. The full LSP server suite passed 2,574 tests, including both new regressions, with six existing ignores and no failures. The result is from the exact PR head. A separate clean build of the merge is replaying the products and pinned Tcl/Tk controls. [LSP server test summary](synced-pr-lsp-server-results.log)
