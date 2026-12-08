## Summary

- Fixes #2489. tclvm placed a multi-line command substitution's error line by searching the statement's text for the substitution's spelling. With two identical substitutions in one statement, the search found the first copy:
  ```tcl
  proc s {} {
    list [set z 1
  p] [set z 1
  p]
  }
  ```
  When the second `p` fails, every tclsh from 8.4 to 9.1 reports `(procedure "s" line 4)`; tclvm reported line 3.
- The search ran in three places, not the two the issue names:
  - `subst::subst_word`, for a substituting word; the issue script takes this path, since `list` has no codegen hook;
  - `Op::EVAL_STK`;
  - the codegen's `stamp_substitution_error_info`.
- The IR already carries each substitution's source span (`WordExpr::CommandSubstitution { source }`, nested `CommandTokens` spans). Codegen now passes that site to the emitters: through the `List` arm per argument, through the assign and return paths, and through a substituting `PUSH`'s word. It records the line on the instruction (`Instruction::substitution_line`), so the VM no longer searches text.
- Emitters that have no site yet (the generic arm, template words, expressions) keep exactly the previous result through `CodegenCtx::statement_line_of`, the old search moved to compile time.
- `Instruction` is serialised in the bytecode cache, so `tcl_bytecode::cache::VERSION` moves from 1 to 2. The cache key hashes only that version, so without the bump a stale artefact from an older build could be misread instead of rejected.
- Codegen and VM only: no analyser, ssa or cfg_builder change.

## Validation

Pinned C Tcl from `make ensure-tcl-deps`: 8.4.20, 8.5.19, 8.6.18, 9.0.5, 9.1.0.

- [x] Four new `tcl-vm-cli/tests/script_errors.rs` cases, each matching all five tclsh releases:

  | Case | Script shape | tclvm before | C |
  |---|---|---|---|
  | issue script | `list [set z 1\np] [set z 1\np]` | line 3 | line 4 |
  | value position (`EVAL_STK`) | `set y [list [...] [...]]` | line 3 | line 4 |
  | single-command stamp | `set y [list [p {\n}] [p {\n}]]` | line 2 | line 3 |
  | top level | `list [...] [...]` outside a proc | already matched | (guard case) |

  The cases failed before the fix (`notes/2489/red.log` in the audit tracker) and pass after.
- [x] Fresh `tclvm --tcl-version X` matches each tclsh on all cases, plus a variant whose two substitutions differ.
- [x] New unit test `compile_service::tests::identical_substitutions_keep_their_own_lines`: the two `PUSH`, the two `EVAL_STK` and the two stamped lines are `[2, 3]`. The old search gives `[2, 2]`.
- [x] `cargo test -p tcl-compiler --no-fail-fast`: 10522 passed, 0 failed, 6 ignored.
- [x] `LANG=C.UTF-8 cargo test -p tcl-vm --no-fail-fast`: 1748 passed, 0 failed.
- [x] `cargo test -p tcl-vm-cli --no-fail-fast`: 39 passed, 0 failed.
- [x] `cargo test -p tcl-bytecode --no-fail-fast`: pass.
- [x] `make rust-check`: pass, including `cargo xtask command-backing --check`.
- [x] `make prep-pr`: pass.

## Compiler / diagnostics checklist (when touching compiler behaviour, diagnostics, or analysis contracts)

- [x] Did this change alter a compiler fact contract? No. Codegen now reads an existing IR span; the bytecode cache format version is bumped for the new instruction field.

🤖 Generated with [Claude Code](https://claude.com/claude-code)

https://claude.ai/code/session_017u5g3MMf7MtjHZG48h93SS
