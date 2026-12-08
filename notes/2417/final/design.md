# Structural top-level identity (#2417, C115, C116, P65)

PR [#2780](https://github.com/bitwisecook/tcl-lsp/pull/2780) fixes all four. It merged to `rust` as bd30dcbd1 with every CI job green. This note records the design and what the work established, for anyone touching function identity again.

## Root cause

The compiler identified the top-level script only by its display label `::top`. A user `proc top` has the same qualified name, so every structure keyed or branched on that string merged the two units:

| Symptom | Owner | Finding |
| --- | --- | --- |
| `diag`, `explore`, `dataflow` exit 101 (SSA variable index out of bounds via `taint::apply_module_variable_traces`) | taint lookup by name | #2417 |
| Explorer drops the script's call to `::helper` and marks `::other` nonuniform | `unit_scope` caller fact table | C115 |
| Script escape summary and AOT slot identities overwritten | `var_escape`, `common_aot_plan` | C116 |
| `catch` in `proc top` invokes generically instead of `beginCatch4` | CFG/SSA `name == "::top"` checks gave the procedure top-level semantics | P65 |
| `compwasm` emits two `::top` exports, which wasmtime rejects | WASM backend | new, found during the fix |

## The C Tcl model

C Tcl never names the script. `CompileEnv.procPtr` is NULL when the compiled code is not a procedure body, and procedure frames carry `FRAME_IS_PROC` (`CallFrame.isProcCallFrame`). The fix follows that model: identity is a role, and the name is only a label.

## Design

- `cfg::Function.top_level: bool` is the role, set only by `CfgBuilder::build_top_level_function` and `CompilationUnit::build_top_level`. `Function::new_top_level` builds one for tests.
- `cfg::TOP_LEVEL_NAME = "::top"` is a display label, and remains a valid resolution context: `resolve_internal_call` drops the last segment to give `::`.
- `cfg::TOP_LEVEL_KEY = ""` is the script's key in maps keyed by qualified procedure name. No qualified Tcl name is empty, so the key cannot collide. `Function::scope_key()` returns it for the script and the procedure name otherwise.
- Typed identities replace name matching:
  - `FunctionUnitIdentity` (TopLevel / Procedure / Other) in taint and compiler checks;
  - `AotFunction` (TopLevel / Procedure) in the AOT plan;
  - `CallerScope` (Script / Procedure / Extra) in `unit_scope`.
- `CompilationUnit::function(name)` looks up procedures only. The script is `cu.top_level`.
- WASM: the entry point owns the `::top` export because the host ABI invokes it by that name. A procedure named `::top` is not exported (`push_procedure`) and is still reached through the funcref table declared by `elem_declared`. WAT identifiers are deduplicated with `name#index`.
- Report surfaces separate the script from procedures:
  - `NativeTierReport.top_level`;
  - explorer `nativeLowering.topLevel`;
  - dataflow `FunctionInputs.top_level`;
  - `DeadStore.top_level`;
  - the GUI chooser's "(script)" entry, selected by index.

Contract text: `docs/design/compiler/compilation-unit-contracts.md` item 4, "Top-level identity is structural".

## Cross-file implications checked

`source`, `package require`, `pkgIndex.tcl`, tclIndex/auto_index, workspace indexes, `CallSiteEvidence` (keyed by callee), call hierarchy and CLI graphs (`"<top-level>"`), and MCP all relate files by file or callee, never by the script's label. Each file's script is its own unit. A library `proc top` beside scripts in other files must report exactly as the renamed control does.

W211 is legitimately absent after `source`, `package require`, or an unknown command, because the callee may read the caller's frame. Product tests therefore compare against a renamed control rather than asserting W211 in every file.

## Regression tests

- `rust/tcl-cli/tests/top_level_identity_cli.rs` (7 tests):
  - diag, explore and dataflow on Tcl 8.6 and 9.0;
  - parity with a renamed control;
  - dataflow separation;
  - the C115 explorer facts;
  - `dis` showing `beginCatch4`;
  - unique `compwasm` exports;
  - the multi-file project.
- `rust/tcl-lsp-db/tests/compiler_check_corpus.rs` `compiler_check_memo_matches_uncached_with_a_proc_named_top`.
- Unit tests in `taint_interproc.rs`, `unit_scope.rs` and `ssa.rs`. The SSA tests include the negative case: a non-top-level function named `::top` gets no top-level alias definitions.

The pre-fix baseline binary reproduced every symptom in the table above.

## Open follow-ups

- C119: method qnames and synthetic body-unit labels (for example `::apply#0`) can still share a key with a procedure, for example in `optimiser/elimination.rs` `Defined::of`.
- C120: the script's resolution context ignores `top_level_namespace`.
