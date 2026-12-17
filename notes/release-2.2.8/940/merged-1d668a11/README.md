# #940 C247: merged replay on `rust` `1d668a11`

Chunk 14, 2026-12-17. PR #3119 (`claude/2.2.8-14-940`, head `b04881f2`) merged at `1d668a114c0f5eab3c70e5ad08ff238bb9083d93`. This replay used a clean build of the merge: `cargo clean`, then debug `tcl` and `tcl-lsp-server`, with `tcl_probe.py --require-fresh` reporting fresh. Codes S100, S101 and S102 under Tcl 8.4–9.1 profiles, with the tclsh oracle. Settled LSP on `tcl8.6` and `tcl9.0`. The raw output is in [replay.txt](replay.txt).

- The reporter's conditional accumulator ([d](../cases/d-accum-cond.tcl)) and its proc form ([m](cases/m.tcl)) are clear on all five profiles, and settled LSP gives 0 diagnostics. Before the fix, both drew S100 at the `{}` initialisers.
- Cases a, c and h stay clear. That makes 25/25 AGREE_CLEAN.
- The controls fire unchanged: e (S101 at 1:44), f (S100 at 2:14), g (S102 at 1:63), [i](cases/i-genuine-loop-exit.tcl) and [k](cases/k.tcl) (int vs list at the loop exit, S100), and [j](cases/j-genuine-oscillate.tcl) and [l](cases/l.tcl) (real oscillation, S100 + S101 + S102).
- Every case runs ok under tclsh 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0.

Fix: `rust/tcl-compiler/src/shimmer/phi.rs`. The out-of-loop arm resolves a shimmered incoming through its phis, following binding versions and executable edges, down to its non-empty definitions. The regression is `conditional_list_append_940`, plus four phi tests. Gates: `make rust-check` and `make prep-pr` passed on `41ccd550`. `cargo test -p tcl-compiler` gave 10799 passed. The exact-head Codex review was clean.

Issue verification: https://github.com/bitwisecook/tcl-lsp/issues/940#issuecomment-7821641140
