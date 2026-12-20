# C61 standalone verification on merged rust

Fresh standalone runner built from clean rust `294af8a9d6db35e4033171b8db935f4b7c9775ea` after #3037. All pinned shells reported the exact versions in `rust/tcl-dialect/data/reference-toolchains.tsv`.

```bash
cd /workspace/wt-04-c61
source /workspace/.toolchains/activate.sh
source scripts/dev/agent-build-env.sh
export TCL_TOMMATH_DIR=/workspace/tcl-lsp/tmp/tcl9.0.5/libtommath
cargo build --locked --jobs 2 --manifest-path runtime/rust/Cargo.toml --features engine --example run_script
python3 /workspace/scratch/04-c61/replay.py /workspace/wt-04-c61 /workspace/scratch/04-tcl-bin
cargo test --locked --jobs 2 --manifest-path runtime/rust/Cargo.toml --features engine --test wide_min_spelling
```

All 20 C61 comparisons match exactly in stdout, stderr and exit status under Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0, using script files and stdin. The archived `classic-wide.tcl` covers shifts, expression arithmetic, the minimum wide value and direct increment. The additional `classic-dynamic-expr.tcl` uses procedure arguments to exercise run-time expression arithmetic. Tcl 8.4.20 gives `-8` for add, multiply, negate and division, and `9223372036854775807` for subtract. The newer Tcl releases widen all five operations.

Thirteen of 20 separate increment-dispatch comparisons match. All seven mismatches involve C167. Tcl 8.4.20's command and traced fallback produce `0` for a held long where standalone returns the wide minimum spelled `-8`. Tcl 9.0.5 and 9.1.0 wrap the compiled local scalar immediate to `-9223372036854775808` where standalone widens to `9223372036854775808`. All 40 runs exit successfully with empty stderr for both runners.

`replay.jsonl` contains all 40 process outcomes. `replay.txt` shows their comparisons. `build-tommath.log` and `wide-min-tests.log` contain the build and test receipts. `classic-wide.tcl`, `classic-incr-after-expr.tcl` and `classic-incr-dispatch.tcl` come verbatim from the audit branch's `notes/2933/repros/`.
