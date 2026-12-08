## Summary

- Fixes #2273 and audit finding C45: `interp exists`, `issafe`, `children`/`slaves`, `recursionlimit`, `hidden`, `hide`/`expose`, `invokehidden` and `marktrusted` in the bytecode VM looked their path up as a direct child name. A nested path such as `{a b}` was reported missing (`exists` returned 0) even though `interp eval {a b}` reached the interpreter. Every one now resolves through `Vm::resolve_interp_path`, the owner that `eval`, `delete`, `limit`, `bgerror`, `debug` and `alias` already use.
- `interp marktrusted` on a missing path now raises `could not find interpreter`. All five pinned releases do; the VM previously succeeded silently.
- No new helper; the existing name-keyed helpers now take a path.

## Validation

Pinned C Tcl from `make ensure-tcl-deps`: 8.4.20, 8.5.19, 8.6.18, 9.0.5, 9.1.0.

- Issue script on fresh `tclvm --tcl-version X`: before, `0` / `1` / `could not find interpreter "a b"` on all five releases. After, `1` / `0` / `1`, matching each tclsh on stdout, stderr and exit status.
- New `safe_interp_e2e::interp_path_subcommands_resolve_nested_paths` runs one script under 8.4–9.1 (plus `children` on 8.6–9.1). It failed before the fix (`V8_4: 0 0 0`) and passes after. The expectations are the identical output of all five tclsh releases.
- `LANG=C.UTF-8 cargo test -p tcl-vm --no-fail-fast`: 69 binaries, 1748 passed, 0 failed. Rebased onto f4335bdd2: 1749 passed, 0 failed.
- `make rust-check`: pass. This includes `cargo xtask command-backing --check` (393 core commands backed).
- `make prep-pr`: pass, no formatting changes.

Known differences that this PR leaves alone (recorded in the audit tracker):
- C121: the `interp` subcommand table is not release-gated. `children` is accepted under 8.4/8.5.
- C122: missing-interpreter errors carry `NONE` instead of `TCL LOOKUP INTERP <path>` on 8.5+. Queued with #2342.
- C123: the WASM runtime's own interp-path divergences.

#2276 (nested `interp create`) follows as a separate PR on top of this lookup.

## Compiler / diagnostics checklist (when touching compiler behaviour, diagnostics, or analysis contracts)

- [x] Did this change alter a compiler fact contract? No — runtime only.

🤖 Generated with [Claude Code](https://claude.com/claude-code)

https://claude.ai/code/session_017u5g3MMf7MtjHZG48h93SS
