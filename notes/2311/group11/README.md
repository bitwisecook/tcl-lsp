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

## Review round (opus reviewer, 2026-12-08)

The independent review of the first candidate found one regression and some dead code. Probes are in `review/`.

1. **8.x regression on relative qualified targets.** `review/rel-qualified-upvar.tcl`:
   `proc ::link {} {upvar 1 rel::q alias; …}` called from a proc in `::x` (no `::x::rel`) or in `::y`
   (an empty `::y::rel`). C 8.4–8.6 print `P:0:rootrel` and `Q:0:rootrel`; 9.0/9.1 print
   `P:1:can't access "rel::q": parent namespace doesn't exist` and `Q:1:can't read "alias": no such variable`.
   Base 79857da2 was right for 8.x only by accident (it resolved in the global frame) and wrong for 9.x. The
   first candidate gave the 9.x answer everywhere. `red2-tclsh-parity.log` is the extended vector failing on
   the first candidate under 8.4.
   The root cause is the shared classifier, not `upvar`. C 8.x `ObjFindNamespaceVar` also tries a relative
   qualifier from `::` (the alternate path of `TclGetNamespaceForQualName`), and 9.0 drops it (TIP 278).
   The runtime's `classify`/`classify_at` lacked it for every operation: `review/rel-qualified-edges.tcl` shows
   the same 8.x gap for `set`, `info exists`, `array names`, `unset` and proc reads. The base was already wrong
   for those.
2. The `VarHome::Frame(0)` arms in `vars::make_upvar`/`make_upvar_in` were unreachable: every producer goes
   through `home_at`/`current_home`, which never yield frame level 0. They are removed.
3. Nits: a doc comment on `Interp::upvar_target_at`, the `cmd_var.rs` module header, `leak_free` around the
   hidden-invocation unit test, and vector rows for `namespace eval :: {upvar 0 …}` and `namespace inscope ::`
   (`review/root-upvar-zero.tcl`, all fixed by the patch). All done.

### Second candidate

- `vars::qualified_home` is the one owner for qualified names in `classify` and `classify_at`. It takes the
  context path; under the 8.x flag (`ns_var_global_fallback`, the same fact `ns_scope_fallback` and
  `namespace which -variable` use) and only for a relative name whose context path holds no cell, it takes the
  `::`-rooted path if that path holds one. Creation still targets the context path.
- The TclVM has the same 8.x gap (C150, groups 2/12). So the 8.x relative-qualified rows cannot live in the
  shared `tclsh_parity` vectors yet. They are `runtime/rust/tests/qualified_var_release.rs`, which runs the
  runtime and every live pinned tclsh (`TCL_LSP_REQUIRE_TCLSH=1`) over the same 12 rows.
  `upvar_frame_scope.tcl` keeps the rows both engines pass, now including the root-namespace `upvar 0` rows.
- Red: with the alternate path disabled, `qualified_var_release` fails on 8.4 (`red-qualified-release.log`).
  Green with it.

### Product after-check (second candidate)

Builds: `standalone-wasm-fix2.sha256`. `harness/matrix2.sh` → `after-matrix2.txt` (standalone and WASM, base
and fix, each against C, with line diffs).

- Standalone and WASM match C on all five releases for `2311.tcl`, `2311-controls.tcl`, `upvar_frame_scope.tcl`,
  `review/rel-qualified-upvar.tcl` and `review/root-upvar-zero.tcl`. The same applies to `fallback0.tcl` except
  8.4, whose `invokehidden -namespace` line is C142 (also on base).
- `review/rel-qualified-edges.tcl`, standalone and WASM alike, matches C on 8.4. On 8.5+ it differs in row 11 only (`incr rel::cnt`:
  C `can't read`, runtime `can't set`), the same on base: C152.
- `review/self-and-root.tcl`, standalone and WASM alike, differs in rows F/G/H only (`upvar 0 x x` not rejected), the same on base: C151.

### Suites, second candidate (one Cargo command at a time, `LANG=C.UTF-8`)

- `cd runtime/rust && cargo test --locked --features engine`: 1,030 passed, 0 failed (25 test binaries).
- `TCL_LSP_REQUIRE_TCLSH=1 cargo test --locked -p tcl-vm --test tclsh_parity_e2e`: 2 passed (the VM and the
  expectations against every live tclsh).
- `TCL_LSP_REQUIRE_TCLSH=1 cargo test --locked --features engine --test qualified_var_release --test tclsh_parity`
  (runtime): 2 passed.
- `cargo test --locked -p tcl-vm`: 1,751 passed, 0 failed (69 test binaries).
- `cargo xtask command-backing --check`: `OK: all 393 core registry commands declare a backing the WASM runtime bears out.`
- `make rust-check`: passed (4m02s, after `cargo fmt` in `runtime/rust` for the new helper and test).
- `make prep-pr`: passed, 30 Rust smoke tests.

Product commit a9c8b03f9a on `claude/group11-2311`. PR https://github.com/bitwisecook/tcl-lsp/pull/2800 into `rust`.

## Codex review on PR #2800 (P2, 2026-12-08): undefined `upvar` targets

The review: under 8.x the new alternate path can redirect a write away from a variable an `upvar` alias already
holds, because link installation does not materialise the undefined target. Confirmed.
`review/undefined-target.tcl` (`out-undefined-target/`) and `review/held-which.tcl` (`out-held-which/`) pin
C. On 8.4-8.6, PR head a9c8b03f9a (`sa-fix2`) wrote `::rel::q` for `namespace eval ::x {set rel::q local}`
while `upvar #0 ::x::rel::q link` was live, leaving `$link` unset (`review: 1 {can't read "link": …}`; C:
`0 {local global 1}`); `local-qualified` likewise. Base 79857da2 was right on those rows only because it had no
alternate path, and wrong on `proc-link` and the unqualified fallback.

C: `upvar` creates the target as an undefined `Var` in its table, refcounted by the link. Lookup finds it
(blocking the 8.x alternate path and the global fallback; `namespace which -variable` names it), `info vars`
and `info exists` miss it, and it goes when no link holds it (a proc's alias at return, a re-pointed alias).

### Fix (third candidate)

- `frame.rs`: a cell's `holders` (`Rc<()>`, strong count beyond its own = C's `refCount`) and a link cell's
  `hold` (its share of the target's `holders`, dropped with the link by `put`/`take`, re-pointing, frame pop and
  namespace deletion). `VarTable::hold`/`VarTable::holds`: holds = defined, declared or held.
- `vars.rs`: `link_local_with_origin` and `make_upvar_in` take a hold on a namespace target (`hold_target`;
  a proc-local target has no search path). `qualified_home` and `ns_scope_fallback` decide with `holds`.
- `state_traits.rs`: `namespace_var_exists(_bytes)` (`Tcl_FindNamespaceVar`'s probe) uses `holds`.
- Test: `qualified_var_release::an_alias_holds_its_undefined_target_in_the_search_path`, 11 rows
  (undefined-target.tcl's 6 + held-which.tcl's 5), runtime and every live pinned tclsh.

Red (PR head src, new test): `red-held-target.log` — 8.4 differs in 8 of 11 rows. Green:
`green-held-target.log` (with `tclsh_parity`).

### Product after-check (fix3)

`standalone-wasm-fix3.sha256`; `harness/matrix3.sh` → `after-matrix3.txt` (`out3-*`). Standalone and WASM match
C on all five releases for `2311.tcl`, `2311-controls.tcl`, `upvar_frame_scope.tcl`, `review/undefined-target.tcl`,
`review/held-which.tcl`, `review/rel-qualified-upvar.tcl`, `review/root-upvar-zero.tcl`. Unchanged from base
and fix2: `fallback0` 8.4 (C142), `rel-qualified-edges` row 11 on 8.5+ (C152), `self-and-root` F/G/H (C151), and
`undefined-listing` (`trace add variable` on a missing variable is listed by `info vars`; C lists only the
`variable`-declared one; base too): C169.

Performance: `review/hold-bench.tcl` (`global` and a namespace `upvar` in a 20,000-call loop), PR head vs fix3,
both debug `run_script`, interleaved ×3 under load (`hold-bench.txt`): within run-to-run noise (±5%). No finding.

### Gates, third candidate (`gates-2311h.sh`, one Cargo command at a time, `LANG=C.UTF-8`)

- `cd runtime/rust && cargo test --locked --features engine`: 1,031 passed, 0 failed (25 binaries).
- `TCL_LSP_REQUIRE_TCLSH=1 cargo test --locked --features engine --test qualified_var_release --test tclsh_parity`: 3 passed.
- `cargo xtask command-backing --check`: OK (393). `make rust-check`: passed (7m04s). `make prep-pr`: passed (30 smoke tests).
- tcl-vm untouched by this round (runtime-only change), so its suites were not rerun.

Follow-up commit 6ed5ebd2e3 pushed to PR #2800; review thread answered
(https://github.com/bitwisecook/tcl-lsp/pull/2800#discussion_r4849121710).
