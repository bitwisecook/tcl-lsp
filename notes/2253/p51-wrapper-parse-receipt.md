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

## Test-scope correction and product witness

The earlier conclusion that Jim omits `foreach` conflated two registry paths.
`CommandRegistry::project_for_profile` uses `DialectProfile::base_layers`; the
dynamic Jim profile's base layers are empty. The language server does not use
that path for this code action. Its `code_actions::extract_inline_actions`
builds the generic registry and adds iRules, while `inline_proc_in_program`
derives its `LexerConfig` from `analysis.dialect`. The production LSP action is
therefore reachable with Jim's grammar and the foreach spec. The LSP's
hover/analysis command store is another path: Jim's `default_context_registry`
uses `store_profile("jim")`'s plain Tcl store, adds Jim's own core surface,
then filters inherited Tcl rows through Jim's roster. `foreach` is available
there as well (the fresh LSP hover receipt confirms it).

The staged `inline_proc_jim_foreach_test.patch` remains a unit test with
`test_registry()` (an unprojected default registry), but the product path does
not need a new registry row. Use a server integration test through ordinary
`textDocument/codeAction` instead. `jim.rs` already has both
`a_tcl_jim_document_is_analysed_as_jim` and
`project_configuration_selects_jim_for_a_plain_tcl_document`; the latter can
be extended with the same code-action assertion for the explicit project
`dialect = jim` route.

Exact witness and stored receipts:

- `/tmp/tcl-since-225/2253/jim-foreach-inline-side-effect.tcl` is the original
  Jim program; the server's old inline edit and the resulting script are
  captured in `jim-inline-side-effect-action.json` and
  `jim-foreach-inline-side-effect-transformed.tcl`.
- Original Jim 0.81/0.84 output is `0 0 0`, status 0; after the offered edit it
  is `1 0 0`, status 0. See `foreach-jim{081,084}-{original,transformed}.*`.
- Tcl 8.6/9.0 rejects both original and transformed source with `unmatched
  open quote in list`, status 1; see `foreach-tclsh{8.6,9.0}-*.*`.
- The fresh `tcl-probe` code-action receipts for explicit `tcl-jim` and
  `tcl8.6` both offer the edit before the fix. After it, the Jim action should
  be disabled with a reason naming the `foreach` bindings; the Tcl 8.6 action
  remains enabled because the strict parser rejects the malformed var list.

The synthetic try test is still invalid: `try_control_invocation` strictly
parses selector/variable lists before the compiler's profile-specific
`WordValueRules` check. That is a separate registry grammar contract. The
Make reachability red/green in `current-test-first-{red,green}.log` remains the
right regression for the gate wiring, and the lint's 14-site source receipts
remain `current-lint-source-{red,green}.log`.
