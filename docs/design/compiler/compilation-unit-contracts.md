# Compilation unit contracts and incremental cache

What a pass may assume about the `CompilationUnit` it consumes, and the
per-procedure memo that keeps repeated edits cheap. Read this before adding a
pass input, so that diagnostics stay consistent between top-level and
procedure scopes as a document is edited.

`CompilationUnit::build_for` and its siblings (`build_for_dialect`,
`build_with_options`, `build_for_memoized`) are the compiler's integration
boundary for editor features: one `CompilationUnit` carries IR, CFG,
per-function SSA/core facts (`FunctionUnit`), and, after
`with_interprocedural`, the interprocedural summary — reused by diagnostics
and every downstream pass.

This path runs on every edit, so the per-procedure lattice memo is part of the
contract: `build_for_memoized` normalises each procedure body to offset 0 and
hands it to a `ProcLatticeCache` — in the server, salsa's `function_lattice`
query keyed by `FnLatticeKey` — then rebases the returned `FunctionUnit`
through `base_offset`. The result must be byte-identical to an unmemoised
build.

## What a pass may assume

1. **Single source of truth.** New pass inputs come from `CompilationUnit` /
   `FunctionUnit` facts, never from a pass-local parse/lower pipeline. TclOO
   method bodies are first-class: `CompilationUnit::methods` holds a
   per-method `FunctionUnit` and `interproc.methods` a `MethodSummary`.
2. **Memo safety.** The memo key is the offset-0 body IR, qualified name,
   parameters, module `CfgContext`, dialect, interprocedural parameter seeds,
   known classes, and trace facts — never the body's position. A reused unit
   must preserve range correctness (`abs_span` / `abs_pos`) and
   dialect-sensitive behaviour. Source-order binding entry states can change
   the CFG without changing the closed module context. After rebasing, a memo
   result is reusable only when its CFG equals the current procedure CFG;
   otherwise the ordinary fresh build supplies the current timeline effects.
   Two other memo results are never reused, both built fresh: a procedure
   whose flow graph carries module-derived instance-option writes, which its
   body alone cannot rebuild, and a lattice that read another procedure of
   the module — the default `info default` names, a callee's transfer
   summary — which its key cannot carry. The second marks itself
   (`SccpResult::reads_module`, set wherever the driver could have read the
   module's procedures, also in the memoised build that holds none: there,
   at a call whose head may name a procedure a summary answers for — at the
   deep tier, in a module that rebinds no builtin, a head no registry
   command answers to under the run's trust), and
   the fresh build runs with the module's procedures in hand; every other
   reader of the per-procedure memo — the checks, the rewrites, the taint
   cascade — takes the unit's lattice for such a procedure too.
3. **Top-level parity.** Top-level and procedure units keep the same fact
   shape (`cfg`, `ssa`, `sccp`, `types`, …) so consumers need no
   mode-specific paths.
4. **Top-level identity is structural.** The top-level script is
   `CompilationUnit::top_level`, its CFG has `Function::top_level` set, and
   it has no procedure name. That mirrors C Tcl, which compiles the script
   with `CompileEnv.procPtr == NULL` and marks procedure frames
   `FRAME_IS_PROC`. `"::top"` (`cfg::TOP_LEVEL_NAME`) is only a display
   label and a command-resolution context for the global namespace. A
   procedure may be called `top`, so never test a role by that string. A map
   keyed by procedure name stores the script under `cfg::TOP_LEVEL_KEY` (the
   empty string, which no qualified name can be) via
   `Function::scope_key`, or keeps the script in a field of its own.
   `CompilationUnit::function` looks up procedures only (#2417).
5. **Interprocedural dependency.** A change to call edges, purity, or
   constant-return modelling must revalidate proc folding (O103) and taint
   propagation (T-series) consumers.

Source-order registry-effect projection keeps completed root-boundary states
separate from historical observations. A retained user call joins the closed
boundary effects rather than introducing arbitrary command-table mutation.
So does a command typed lowering consumed (`incr y`, recorded in
`command_binding_sites`) whose head the module answers with exactly one of
its own procedures: it calls that procedure (#2408). A typed head with any
other unexpected target still makes command resolution opaque.
Independently callable method and body units replay from those boundaries, so
pre-definition missing candidates do not turn known helpers into unresolved
handlers. Actual missing targets and opaque mutations remain barriers.

## Anchors

- `rust/tcl-compiler/src/compilation_unit.rs` — `CompilationUnit`,
  `FunctionUnit`, `ProcLatticeCache`, `LatticeRequest`, `UnitBuildOptions`
- `rust/tcl-compiler/src/interprocedural.rs` —
  `build_interprocedural_analysis`
- `rust/tcl-lsp-db/src/lib.rs` — `compilation_unit`, `function_lattice`,
  `FnLatticeKey`, `CfgContext`
- `rust/tcl-compiler/src/analyser/` — CU-assisted semantic diagnostics

## Failure modes

- A memoised unit reused after text drift, giving wrong ranges or messages.
- A pass rebuilding local IR/SSA and diverging from the CU-backed result.
- Interprocedural summaries stale relative to per-proc updates.
- Missing top-level/proc parity, so a diagnostic works in only one scope.
- The script and a procedure named `top` sharing a fact, a memo entry, or an
  export, because a role was read from the `::top` label (#2417).

## Tests

- `rust/tcl-compiler/src/compilation_unit.rs` unit tests.
- `rust/tcl-lsp-db/src/lib.rs` incremental-versus-fresh differential tests.
- `rust/tcl-lsp-server/tests/e2e/` — the diagnostic end-to-end suites.
- `rust/tcl-cli/tests/top_level_identity_cli.rs` and
  `compiler_check_memo_matches_uncached_with_a_proc_named_top` in
  `rust/tcl-lsp-db/tests/compiler_check_corpus.rs` — a procedure named `top`
  beside the script, through the CLI and the memoised path.

## See also

- [cfg-ssa-fact-model.md](cfg-ssa-fact-model.md)
- [compiler architecture overview](architecture.md)
