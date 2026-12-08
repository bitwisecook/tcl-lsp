## Summary

- Fixes #2310. Tcl 8.4's `switch` treats every leading word that starts with `-` as an option. Later releases stop scanning while two words remain. 8.4 also lets a later mode replace an earlier one instead of raising `option already found`, and it has its own usage message. As a result, `switch [v -exact] {-exact {…}}`, `switch $d {…}` with `d` set to `-exact`, and `switch -glob {-x …}` all raise `bad option` in tclsh 8.4, but tclvm matched an arm. `switch [v -exact] -exact {…} default {…}` takes the `default` arm in 8.4; tclvm raised a duplicate-option error.
- The owner is the shared `switch` command: `tcl_cmd_core::switch::parse_options_for_call`, called by both tclvm and the WASM runtime. Under 8.4 it now scans every leading `-` word and lets the last mode win. Under 8.4 and 8.5 it reports C's `?switches? string pattern body ... ?default body?`.
- The issue pointed at the CFG flattening in `cfg_lower.rs`. Bytecode codegen does not use that flattening here: it never flattens `switch` under 8.4 (`release_compiles_switch`), so every 8.4 `switch` already ran as the command, and the command's scan was wrong. The CFG predicate decides flattening only for analysis builds (`with_faithful_exceptions`). This PR leaves it alone, and the audit tracker records the remaining analysis-side difference for its owner.

## Validation

Pinned C Tcl from `make ensure-tcl-deps`: 8.4.20, 8.5.19, 8.6.18, 9.0.5, 9.1.0.

- [x] New tclsh parity vector `switch_option_scan`, with 21 cases, run from file and from stdin. The `.expect` file is the pinned tclsh output. The cases cover:
  - command, variable and interpolated subjects, at top level and inside procs
  - `--`, repeated modes, too few words, odd pattern counts, and `-nocase` under 8.4

  The vector fails on `rust` (`switch_option_scan on V8_4 from File`) and passes after the fix. The WASM runtime shares the fixed owner and passes it too, so it is not in `runtime.skip`.
- [x] Probe output: tclvm matches C on all five releases. Before the fix it differed on 8.4 (13 cases) and 8.5 (usage text).
- [x] Crate suites, one Cargo command at a time: tcl-cmd-core 203 passed, tcl-vm 1751 passed, runtime/rust 1029 passed. No failures.
- [x] `make rust-check`: pass, including `cargo xtask command-backing --check`.
- [x] `make prep-pr`: pass.

Performance: the 8.4 scan reads every leading `-` word instead of stopping two words short, so it may look at two more words. Nothing else changes.

## Compiler / diagnostics checklist (when touching compiler behaviour, diagnostics, or analysis contracts)

- [x] Did this change alter a compiler fact contract? No. Only the runtime `switch` command changes; the compiler is untouched.

🤖 Generated with [Claude Code](https://claude.com/claude-code)

https://claude.ai/code/session_017u5g3MMf7MtjHZG48h93SS
