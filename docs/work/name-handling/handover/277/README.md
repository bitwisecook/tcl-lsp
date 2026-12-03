# Item 277: `tcl-model`, part 4 (one `Diagnostic`)

**[in progress]** Started 3 December 2026 from `9025d1b98a` (item 276 completed). The design is [step 5](../../../../design/compiler/crate-split/05-tcl-model.md) (§ *277: one Diagnostic*, § *The golden-diff check*).

Done when (plan): `rg 'pub struct Diagnostic\b' rust/` finds one definition, in `tcl-model`, and golden diffs of LSP published diagnostics, CLI output and MCP output over the conformance fixtures, before and after, are empty except for lines listed in the step design's difference table, and a test fails on any unlisted line.

## Survey at `9025d1b98a`

- `rg 'pub struct Diagnostic\b' rust/` finds two: `analyser/types/diagnostic.rs:40` (with `subject: Option<DiagnosticSubject>` and `signed_data_group_comparison`) and `compiler_checks.rs:204` (with `replacement`, `category`, `source_context` and `payload: CheckPayload`). `tcl-lsp-core`'s `Finding` (`diagnostic_policy.rs:158`) is the third shape, with two `From` impls.
- 97 files name either `Diagnostic` by a compiler path; 154 struct literals named `Diagnostic { … }` across the workspace (some are other crates' own types, e.g. `tcl-bigip`'s validator).
- `scripts/dev/diagnostic-goldens.py` does not exist. Its corpus is 822 `.tcl` files under `docs/work/name-handling/handover/oo-dispatch-probe/` and `tests/fixtures/` (the design counted 815).

## Work packages

| Package | What | State |
|---|---|---|
| P0 | This survey | done |
| P1 | `CodeFix` and `FixSafety` to `tcl_model::diagnostic`; every path rewritten, no re-export | done |
| P2 | `scripts/dev/diagnostic-goldens.py` (CLI `diag`/`lint`/`validate --json`, MCP `analyze`/`validate`/`review`/`code_actions`, LSP `publishDiagnostics` and `codeAction`), and the golden capture on the last commit before P3 | not started |
| P3 | `Diagnostic`, `Producer` (with a closed `Category` from the compiler checks' `category` strings), `Issued<E>` and `Evidence`; convert the analyser's and the compiler checks' emitters; collapse `Finding`'s two `From` impls | not started |
| P4 | Re-capture and diff the goldens; the failing test for unlisted lines; ledgers (`diag-emission` owner rows, `deny.toml` wrappers, retired paths), close-out | not started |

## As built (P1)

- `tcl_model::diagnostic` holds `FixSafety` and `CodeFix` with their classified constructors, moved unchanged from `irules_checks.rs`. The analyser's `types` re-export and `analyser`'s root re-export are gone; 61 files were rewritten (plus three that named them through a module alias: `analyser::CodeFix` in `tcl-lsp-core`'s diagnostic policy and its tests, and `taint.rs`).
- `retired_api_gate` rejects `tcl_compiler::{irules_checks, analyser, analyser::types}::{CodeFix, FixSafety}`.
- The regenerated `module-back-edges.tsv` lost `analyser → irules_checks` (53), `analyser::types → irules_checks` (3) and `taint → irules_checks` (2), and `compiler_checks → irules_checks` fell from 13 to 11: those were the fix types.
- `emit_w105_unbraced_body` imports the fix types at module level, because a second local `use` line took it over the 100-line limit.

## Item 499

No test moved in P1. Test files changed only by the path rewrite: those under `tcl-compiler-it`, `tcl-lsp-core-it`, `tcl-codegen-it` and inline compiler and LSP-core test modules that named the fix types (`git diff --name-only 9025d1b98a <P1 commit>` filtered to test paths). Their review belongs to item 499's passes.

## Checks at the stopping point (P1)

- Workspace clippy `--all-targets -D warnings`: clean.
- `make xtask-gates`: 48 of 50 (`registry-axes`, item 558; `file-sizes`, `tcl-cmd-core/src/clock.rs`; both at base).
- `-it` failure sets: see the item-275 to 277 comparison below.

## Next

1. P2: write the golden script and capture on the P1 commit. Run the CLI and MCP captures in one process per dialect and the LSP capture with one server per corpus (the design's *Risks*); never start a background server, so drive the LSP through `.claude/skills/lsp-client/lsp_client.py` in the foreground.
2. P3: the merged type. `DiagnosticSubject` and `CheckPayload` stay with their producers as `Evidence`; `replacement` becomes a same-span `RequiresReview` fix (W201 already copies it, `compiler_checks.rs`'s `from_path_concat`).
3. P4: diff, the failing test, the ledgers and the close-out.
