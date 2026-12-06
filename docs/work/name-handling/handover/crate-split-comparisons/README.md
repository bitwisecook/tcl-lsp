# Crate-split output comparisons

Before/after checks for the crate-split items (255 onwards): `tcl dis` bytecode, CLI diagnostics and CLI optimise output. Items 257 and 284 were parked before these ran against their trees; this folder holds everything needed to run them.

## Contents

- `dis-corpus.txt`: 39 files (25 from tcllib 2.0, 14 from the Tcl 9.0.4 library), repo-relative. Used for `dis` and `opt`.
- `diag-corpus.txt`: 185 files: the 39 above, plus 138 under `samples/` and 8 under `tests/`. Repo-relative.
- `run.sh <dis|diag|opt> <tcl-binary> <outdir>`: runs one check over its corpus, writing one file per input and dialect.
  - `dis` and `opt`: dialects tcl8.4, tcl8.6, tcl9.0 and tcl9.1.
  - `diag`: one run with the auto dialect, plus tcl8.4 and tcl9.0 runs for the tcllib and Tcl-library files.
  - Output paths are rewritten to repo-relative form, so runs from different checkouts compare.
  - `TCL_LSP_REPO` selects the checkout whose `tmp/`, `samples/` and `tests/` the corpus reads; it defaults to the checkout holding the script.
- `compare.sh <dis|diag|opt> <outdir>`: diffs a run against the baseline and writes `<outdir>.diff` on a mismatch.
- `baselines-283.tar.gz`: the outputs of the `tcl` binary built at `b22f650b07` (item 283; its last code change is `062d1f708c`). It holds 156 `dis` files, 263 `diag` files and 156 `opt` files.

The corpus reads `tmp/tcllib-2.0` and `tmp/tcl9.0.4`. The session-start hook fetches both; otherwise run `.claude/skills/fetch-tcl-source/fetch_tcl_source.sh` and `scripts/dev/ensure-test-deps.sh`.

## Running

```bash
cargo build -p tcl-cli --bin tcl
```

```bash
docs/work/name-handling/handover/crate-split-comparisons/run.sh dis target/debug/tcl /tmp/cmp-dis
```

```bash
docs/work/name-handling/handover/crate-split-comparisons/compare.sh dis /tmp/cmp-dis
```

Repeat with `diag` and `opt`. On a debug build, `dis` takes about 1.5 minutes; `diag` and `opt` take longer.

## Verification

On 5 December 2026, the 283 binary reran through these scripts and reproduced all three baselines byte for byte.

The original runs had also kept SHA-256 hashes of `explore --show opt --json` output. They are dropped here, because that output depends on the working directory and the recorded hashes could not be reproduced.

## Expected results

Items 256 to 284 moved code without changing behaviour, so all three comparisons should be identical at their heads. Any difference is a regression until shown otherwise.
