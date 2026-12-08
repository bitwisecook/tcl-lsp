# #2343 — group 11 receipts (also C95)

Owner: group 11 agent (session_017u5g3JVd1qKpkKB6WB3owE). Product branch `claude/group11-2343` from rust
79857da2, in worktree `/home/user/wt-2343` with its own `CARGO_TARGET_DIR` (`scripts/dev/agent-build-env.sh`).

## Builds

The same recipe as `notes/2311/group11/README.md` (fresh `run_script`, engine-enabled `tcl_runtime.wasm`, `tcl`
for `compwasm`). Hashes are in `binaries.sha256`: base 79857da2 and the candidate. C oracles are
`tmp/tcl{8.4.20,8.5.19,8.6.18,9.0.5,9.1.0}`. The harness is `notes/2311/group11/harness/`.

## Reproduction (before)

- `issue-2343-puts.tcl` (the issue program with `puts`): C 8.6.18, 9.0.5 and 9.1.0 print
  `TCL LOOKUP COMMAND nosuch`; 8.5.19 prints `NONE` (8.4 has no options dictionary). Standalone base prints
  `NONE` on every release. The WASM product (`tcl compwasm` + base `tcl_runtime.wasm`) also prints `NONE`
  (`out-issue-2343-puts/wasm-base-9.0.stdout`). The bare issue program (`issue-2343.tcl`) prints nothing, so
  it only shows the code through the generic-invoke options; the `puts` form is the product comparison.
- `unknown_command_codes.tcl` (the C95 controls) covers:
  - `catch {nosuch}` with `$::errorCode`, and the options form;
  - with `::unknown` renamed away, five names (`missing_command`, `a b`, `a]b`, `a"b`, `a\b`);
  - a stale `namespace import` after its source is deleted;
  - an overriding `::unknown` that raises `{CUSTOM X}`.

  C gives `NONE` on 8.4/8.5 and `TCL LOOKUP COMMAND <exact name>` from 8.6, and keeps `CUSTOM X` everywhere.
  Standalone and WASM base give `NONE` for every miss on 8.6, 9.0 and 9.1.
- `matrix.txt`: base differs from C on 8.6/9.0/9.1 in 9 standalone and 9 WASM rows
  (`issue-2343-puts`, `unknown_command_codes`, `c95-probe`).

## Regression first

`unknown_command_codes.tcl` and `.expect` join the shared `rust/tcl-vm/tests/data/tclsh_parity` vectors.
`gen_expect.py` renders the expectation from the five pinned interpreters. Red on 79857da2
(`red-tclsh-parity.log`, `cd runtime/rust && cargo test --locked --features engine --test tclsh_parity`):

```
assertion `left == right` failed: unknown_command_codes on V8_6 from File
  left: "1 {invalid command name \"nosuch\"} NONE\n1 NONE\n…stale 1 {invalid command name \"::import_ns::original\"} NONE\n1 boom {CUSTOM X}\n"
test result: FAILED. 0 passed; 1 failed
```

## Fix

`Interp::invalid_command`, the terminal miss after resolution and `unknown`, now raises through the existing
`error_with_code` with the existing `error_code_list` encoder: `TCL LOOKUP COMMAND <name>`, byte-exact.
`error_with_code` already applies the release filter (`TclVersion::release_error_code`, NONE for this code on
8.4/8.5), so no new release logic is added. The `tcl::mathfunc` miss built the same message and code inline;
it now calls the same helper (unchanged output). This matches the archived `notes/C95/stale-import/c95-import-fix.patch`
(`patch -p1 --dry-run` against 79857da2's file: hunk 1 succeeds at offset 30; the test-first draft applies cleanly too); the shared vector replaces its `parser_gaps.rs` test,
because it runs both engines and the live tclsh. The `codegen_abi` unit test
`invoke_argv_reports_unknown_error_with_options` pinned the old `NONE` on the `tcl_invoke_argv` ABI. It now
expects `TCL LOOKUP COMMAND definitely_missing_command`, the C value for the default 9.0 profile.

Green (`green-tclsh-parity.log`): `test result: ok. 1 passed`.

The runtime exports no `Tcl_EvalObjEx` on `rust`. `include/tcl.h` declares it only for `TCL_HOST_NATIVE`,
and it is defined in `rust/tcl-cshim`, the TclVM host, whose `doors_e2e.rs` already expects
`TCL LOOKUP COMMAND nosuchcmd`. The runtime's C-boundary eval paths are `tcl_invoke_argv` (the unit test above)
and `tcl_eval` (the WASM product rows).

## After the fix

`matrix.txt`: 0 differing rows for the candidate, standalone and WASM, on every release, for all three scripts.

## Suites (one Cargo command at a time, `LANG=C.UTF-8`)

- `cd runtime/rust && cargo test --locked --features engine`: 1,028 passed, 0 failed (`runtime-full-results.txt`).
- `TCL_LSP_REQUIRE_TCLSH=1 cargo test --locked -p tcl-vm --test tclsh_parity_e2e`: 2 passed. The VM already
  matches C on the new vector, and the expectation matches every live tclsh (`vm-parity.log`).
