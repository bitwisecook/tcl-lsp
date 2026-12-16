# Classic Tk inventory, C237–C239

On `2ecf049ad`, the product regressions in `f9aa131d0` failed at W001 on `canvas rotate` and TK1003 on frame `-backgroundimage` under Tcl 9.1. On the candidate both regressions passed through the language server across the five Tcl profiles.

The fresh `e9b19f50e` candidate passed all 39 CLI and settled LSP pairs with the generated ledgers in the worktree. The ledgers were committed as `535232ef6`. The binaries recorded the source revision before that documentation-only commit. For each of the [inventory fixtures](../README.md#canvas-release-inventory), set the release in the file's dialect directive and run the CLI with `tcl_probe.py diag --require-fresh --show-suppressed`. Open the same source in the server and wait for settled diagnostics before querying hover and completion inside the method or option word. The themed-scale control applies from Tcl 8.5. [Product results](candidate-products.json)

- Tk 9.0–9.1 expose canvas `rotate` and `image` and menu `id`. Tk 8.6–9.1 expose canvas `imove`. Canvas `move` remains available throughout. The photo argument error on `canvas image` is E002 on the supported profiles.
- Frame `-backgroundimage` and `-tile` are available on 9.0–9.1, the three panedwindow proxy options from 8.5, and radiobutton `-offrelief` from 8.4. Earlier profiles emit W136 for the gated options and label their hover as unavailable.
- All 64 native controls matched using the eight Tcl pins and the built Tk libraries under a virtual X display. An additional canvas-to-photo control produced a 12 by 12 photo on Tk 9.0.4, 9.0.5 and 9.1.0, and frame `-bgimg` read back as the canonical background image with tiling enabled. [Native results](native-results.json)

`make codegen` completed and the SpecTcl reference test passed. Repacking the 25 checked-in SpecTcl goldens produced no drift. Pre-PR checks are in progress.

`make prep-pr` passed on `535232ef6`, including all 30 smoke tests. The candidate is published on `codex/2.2.8-09-1710` for the remaining local Rust checks.

After syncing `rust` at `32922c361`, `4bafe95b9` passed all 39 fresh inventory pairs and all eight #3038 class and alias pairs. `make prep-pr` passed with 30 smoke tests on that head, which is pushed to `codex/2.2.8-09-1710`.
