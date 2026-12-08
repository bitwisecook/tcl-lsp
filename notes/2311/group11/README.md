# #2311 — group 11 receipts

Owner: group 11 agent (session_017u5g3JVd1qKpkKB6WB3owE). Product branch `claude/group11-2311` from rust 79857da2.

## Builds (fresh, rust 79857da2)

```bash
source scripts/dev/agent-build-env.sh
export TCL_TOMMATH_DIR=$PWD/tmp/tcl9.0.5/libtommath
(cd runtime/rust && cargo build --locked --features engine --example run_script --tests)
(cd runtime/rust && WASI_SDK_PATH=/opt/wasi-sdk RUSTFLAGS="-C link-arg=--global-base=2097152" \
  cargo build --locked --features engine --target wasm32-wasip1 --target-dir target/wasm-rt-engine)
cargo build --locked -p tcl-cli --bin tcl -p tcl-vm-cli --bin tclvm
```

Hashes: `standalone-base.sha256`, `wasm-base.sha256`. C oracles: `tmp/tcl{8.4.20,8.5.19,8.6.18,9.0.5,9.1.0}/unix/tclsh`
with the matching `TCL_LIBRARY` (`make ensure-tcl-deps`).

## Reproduction (before)

- `2311.tcl` (the issue program): every pinned C release prints `world`, exit 0. The standalone
  `run_script --quiet --tcl-version R` prints `error: can't read "v": no such variable`, exit 1, on all five
  releases (`out-2311/`).
- WASM product (`tcl compwasm --dialect tclR` linked with the engine-enabled `tcl_runtime.wasm` under
  wasmtime, bootstrap in the session's `wasm_run.py`): `::top` returns code 1, `can't read "v": no such
  variable`, `-errorcode NONE`, on 8.6 and 9.0 (`out-2311/wasm-base-*.stdout`).
- `2311-controls.tcl`: the draft's wider controls. C output is identical across releases except the
  documented 8.x/9.x namespace fallback row (`{0 root}` vs `{1 {can't read "v": no such variable}}`).
- `fallback0.tcl`: relative `upvar 0` inside `namespace eval` also misses the Tcl 8.4–8.6 global fallback
  in standalone (C `0 root`, standalone `1 {can't read "r": no such variable}`), the same owner.
  The hidden-invocation line shows a separate option gap on 8.4 (C142).

## Regression first

`upvar_frame_scope.tcl` + `.expect` join the shared `rust/tcl-vm/tests/data/tclsh_parity` vectors, run by
both `runtime/rust/tests/tclsh_parity.rs` (file and stdin entry, five releases) and TclVM's
`tclsh_parity_e2e.rs` (which also checks the expectation against each live tclsh). The expectation is
rendered from the pinned interpreters by `gen_expect.py` (mirrors `tclsh_output`).

Red on rust 79857da2 (`red-tclsh-parity.log`):

```
assertion `left == right` failed: upvar_frame_scope on V8_4 from File
  left: "can't read \"v\": no such variable\n    while executing\n\"return $v\"\n    (procedure \"up\" line 1) ...
test result: FAILED. 0 passed; 1 failed
```

## Fix

The archived `patches/2311/review/fix-only.patch` (applies to 79857da2 with offsets only) routes `upvar`'s
target through the existing frame-addressed classifier (`vars::classify_at`, `home_at`,
`ns_scope_fallback`): a proc level selects its frame table, a namespace-eval or root level selects that
frame's namespace table with the release fallback, and the selected frame's namespace qualifies relative
names. Relative zero keeps the active context (`classify` with the current namespace), which preserves
`invokehidden -namespace`. Link installation, inversion checks and errors keep their routes.

Green (`green-tclsh-parity.log`): `test result: ok. 1 passed`.

## After the fix (fresh builds of the candidate)

Hashes in `standalone-wasm-fix.sha256`. `after-matrix.txt` and `wasm-matrix.txt`:

- Standalone `run_script`: `2311.tcl`, `2311-controls.tcl` and `upvar_frame_scope.tcl` match C stdout, stderr and
  exit status on 8.4, 8.5, 8.6, 9.0 and 9.1.
- WASM product: `2311.tcl` (generic-invoke plan, `::top` code/result) and the two wider scripts (general plan,
  script stdout) match C on all five releases; before the fix all fifteen differ (the general plan's `::top`
  stops at the first failing command and prints nothing).

The harness scripts are in `harness/` (`oracle.sh`, `standalone.sh`, `compare.sh`, `wasm_run.py`,
`wasm_compare.sh`, `c_wasm_like.tcl`, `gen_expect.py`).

## Suites (one Cargo command at a time)

- `make runtime-rust-test`: 1,029 passed, 0 failed (`runtime-full-results.txt`).
- `cargo test --locked -p tcl-vm` with `LANG=C.UTF-8 LC_ALL=C.UTF-8`: 1,751 passed, 0 failed
  (`vm-full-utf8-results.txt`). Without a locale the live `tclsh8.4` witness in `cross_version_vars_e2e` reads
  stdin as ISO-8859-1 and five witness assertions fail; that binary passes 43/43 under `C.UTF-8`. Environment
  only, unrelated to this change.
- `TCL_LSP_REQUIRE_TCLSH=1 cargo test -p tcl-vm --test tclsh_parity_e2e`: both tests pass with every pinned tclsh
  live, so the new expectation is checked against C 8.4.20–9.1.0 (file and stdin).
