# #2253 waiver callers and static try parsing count

Read-only source receipt, 2026-12-07. The workspace remained clean; no Cargo
commands were run.

## Default `LexerConfig` wrapper callers

- `BytecodeCompileService::new(registry)` installs `LexerConfig::default()` in
  `rust/tcl-compiler/src/compile_service.rs:178`. The only non-test in-workspace
  constructor caller is `TclVmEngine::with_registry` in
  `rust/tcl-engine-tclvm/src/lib.rs:483`; `TclVmEngine::new` delegates to it.
  Other matches are compiler/service tests, `site_claims` tests, and VM tests.
  This is the compatibility/profile-less engine entry; profile-aware callers
  use `for_profile` / `compile_for_profile`.
- `extract_single_expr_arg` in `rust/tcl-compiler/src/lowering_hooks.rs:781`
  is `#[cfg(test)]`; its callers are unit tests in that module. Production uses
  `extract_single_expr_arg_with_config`.
- `VarReferenceScanner::new` and `with_cache_size` in
  `rust/tcl-compiler/src/var_refs.rs:201,224` have only test call sites in
  `var_refs.rs` and `ssa.rs`. Production scanner creation uses `with_config`
  or `for_registry`; those derive rules from the document config or registry
  profile. `with_cache_size` is currently exercised only by its unit test.

## Try list parsing (static call-path count; no timing claim)

For a valid procedure-body `try on error variableList handler` that passes the
release-compile proof, the variable list is split four times:

1. `release_compiles_try` calls `registry.try_control_invocation`; the registry
   parser splits the list in `parse_try_control_invocation`.
2. `release_compiles_try` splits the same list again to validate local names.
3. `intern_try_variables` calls `registry.try_control_invocation` again, which
   repeats the registry split.
4. `intern_try_variables` splits it again to collect names.

That is three repeated parses after the first. For a `trap` selector, the
registry parser splits the selector in each invocation and `release_compiles_try`
splits it once more, for three total selector parses. This count follows the
current calls in `control_flow.rs:404-469` and
`tcl-registry/src/registry.rs:263-318,4189-4202`.

The proposed #2253 parser-owner substitutions do not add these calls: they
replace `tcl_syntax::list::split_list` with the already-held `self.word_rules`
at the same sites. They also do not remove the existing duplication. A future
P51 cleanup could return/reuse one parsed try invocation and validated names;
registry parsing must also receive the correct list rules before that could
make Jim's lenient list behavior reachable. `try_on_error_inline_bindings`
has a separate two-split path: registry parses the variable list, then the
inline helper splits it again.

## Test-scope note

The active Jim profile cannot exercise the staged foreach code-action witness:
the shipped `foreach` row in `rust/tcl-registry/src/commands/tcl/foreach_.rs:64`
is `ALL_TCL_AND_IRULES`, so the projected Jim registry omits it. The proposed
try test also uses a synthetic default registry; `try_control_invocation`
strictly parses selector/variable lists before the compiler's profile-specific
`WordValueRules` check. A proper Jim product witness needs a separate registry
surface/list-rules change. For this gate issue, the viable red/green regression
is the Make reachability check in `current-test-first-red.log` and
`current-test-first-green.log`; the lint's 14-site source red/green receipts
are `current-lint-source-red.log` and `current-lint-source-green.log`.
