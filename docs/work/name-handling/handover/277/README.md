# Item 277: `tcl-model`, part 4 (one `Diagnostic`)

**[completed]** 3 December 2026. Started 3 December 2026 from `9025d1b98a` (item 276 completed). The design is [step 5](../../../../design/compiler/crate-split/05-tcl-model.md) (§ *277: one Diagnostic*, § *The golden-diff check*).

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
| P2 | `scripts/dev/diagnostic-goldens.py` (CLI `diag`/`lint`/`validate --json`, MCP `analyze`/`validate`/`review`/`code_actions`, LSP `publishDiagnostics` and `codeAction`), and the golden capture on the last commit before P3 | done |
| P3 | `Diagnostic`, `Producer` (with a closed `Category` from the compiler checks' `category` strings), `Issued<E>` and `Evidence`; convert the analyser's and the compiler checks' emitters; collapse `Finding`'s two `From` impls | done |
| P4 | Re-capture and diff the goldens; the failing test for unlisted lines; ledgers (`diag-emission` owner rows, `deny.toml` wrappers, retired paths), close-out | done |

## As built (P1)

- `tcl_model::diagnostic` holds `FixSafety` and `CodeFix` with their classified constructors, moved unchanged from `irules_checks.rs`. The analyser's `types` re-export and `analyser`'s root re-export are gone; 61 files were rewritten (plus three that named them through a module alias: `analyser::CodeFix` in `tcl-lsp-core`'s diagnostic policy and its tests, and `taint.rs`).
- `retired_api_gate` rejects `tcl_compiler::{irules_checks, analyser, analyser::types}::{CodeFix, FixSafety}`.
- The regenerated `module-back-edges.tsv` lost `analyser → irules_checks` (53), `analyser::types → irules_checks` (3) and `taint → irules_checks` (2), and `compiler_checks → irules_checks` fell from 13 to 11: those were the fix types.
- `emit_w105_unbraced_body` imports the fix types at module level, because a second local `use` line took it over the 100-line limit.

## Item 499

No test moved in P1. 26 test files changed only by the path rewrite: those under `tcl-compiler-it`, `tcl-lsp-core-it`, `tcl-codegen-it` and inline compiler and LSP-core test modules that named the fix types (`git diff --name-only 9025d1b98a fd49f7e578` filtered to test paths). Their review belongs to item 499's passes.

## Checks at the stopping point (P1)

- Workspace clippy `--all-targets -D warnings`: clean.
- `make xtask-gates`: 48 of 50 (`registry-axes`, item 558; `file-sizes`, `tcl-cmd-core/src/clock.rs`; both at base).
- `-it` failure sets at `fd49f7e578` compared by failing test name against the item-275 baseline runs (`RUST_MIN_STACK=67108864`, `TCL_LIBRARY` unset, `TCL_LSP_JIMSH` set to the jimtcl oracle): `tcl-compiler-it` 1,577, `tcl-codegen-it` 108, `tcl-vm-it` 59 and `tcl-lsp-core-it` 1,365 failures, each the same set as the baseline (no test fails only at this head, none newly passes). `tcl-lsp-server-it` (P1 rewrote imports in two server files) failed 36 against 39 at the last server baseline, `4cf36ac016`: four baseline failures now pass, and one, `navigation_public::workspace_symbol_finds_a_symbol_in_an_unopened_indexed_file`, failed only here, on its 30-second wait for workspace indexing while the whole suite ran. It passed five times alone and in two further runs of the full `navigation_public` binary at four threads (whose seven failures are the baseline's), so it is load-sensitive timing, not a regression from the import rewrites.
- The root `Cargo.lock` missed `tcl-model`'s `bitflags` dependency from item 276; it is added with this note.

## As built (P2)

- `scripts/dev/diagnostic-goldens.py capture OUT` writes `cli.jsonl`, `mcp.jsonl` and `lsp.jsonl`, one JSON line per (surface, verb, dialect, file), over the 822 corpus files. The CLI runs one process per verb (`diag`, `lint`, `validate --json`) and dialect. MCP runs a fresh `tcl-mcp` per file and dialect with the `analyze`, `validate`, `review` and `code_actions` tools (the last over the whole file). The LSP runs one `tcl-lsp-server` per corpus row (each corpus root's immediate subdirectory) in the foreground through `lsp_client.py`, waits for the workspace scan and each file's deep pass, then records the last `publishDiagnostics` and a whole-document `codeAction`; a file that is not UTF-8 is opened decoded with replacement characters, as an editor would.
- Two departures from the design's *Risks* line, both found by the P4 runs. One MCP server per dialect made the output depend on process history: a server numbers its source-advice tokens and interned names across every call it answers, so a timeout restart at a different point on the two sides changed 71 rows' tokens and `implementation:N` ids (no other field). One LSP server per corpus root was killed for lack of memory during the `oo-dispatch-probe` scan (over 11 GB) on the first file; a row per server stays near 1 GB.
- Each file runs under its declared dialect (`auto`); `f5-irules` and `tcl8.4` are forced over the whole corpus for the CLI and MCP; `jim` is forced over the Jim rows only (`DIALECT_ROWS`), because `tcl diag --dialect jim` panics on five other corpus files at base and at the end of 277 (item 560) and the CLI stops at the first panic.
- An MCP or LSP call that does not answer within `--timeout` (120 s by default) is recorded as `{"failed": ...}` and the server replaced, so one hung file cannot stall the run; an LSP server that dies is replaced for the rest of its row. Under MCP the four raw-encoding files (`encodings-channels/raw/`) time out every tool, at base and head.
- Normalisation sorts object keys and every list of objects carrying a `code` by (start, end, code, whole entry), and writes paths relative to the repository root; nothing else changes. `diff BASE HEAD [--allow FILE]` prints `-`/`+` lines and exits 1 on any line not in the allow list.
- The failing test the design asks for is `scripts/dev/test_diagnostic_goldens.py` (10 cases, `make check-diagnostic-goldens-script`, a prerequisite of `make xtask-check`): an unlisted difference fails, a missing file fails, a listed line passes and covers only itself, order within a file does not matter, and messages are compared exactly.

## As built (P3)

- `tcl_model::diagnostic` holds `Diagnostic { code, span, severity, message, fixes, producer }` (deriving `Hash`), `Producer { Analyser, CompilerCheck(Category), Optimiser, SourceStyle, SourceDecode, SslicTcl, Xc, BigipModel }` (moved from `tcl-lsp-core`'s diagnostic policy, so the other producers moved with it) and the closed `Category { Sccp, Gvn, Shimmer, Taint, Irules }`, the compiler checks' former `category` strings. `Producer::as_str` keeps the wire spellings; every compiler check still reads `compiler-check`.
- `tcl_compiler::issued::Issued<E> { diagnostic, evidence }` reads as its `Diagnostic` through `Deref`/`DerefMut`, so the field reads of `.code`, `.span` and the rest did not change. It is ranked `tcl-diagnostics` (11) in `module-layers.tsv`, beside `analyser::types::diagnostic`.
- The analyser's `Diagnostic` is `Issued<AnalyserEvidence>` (`subject`, `signed_data_group_comparison`); the compiler checks' is `Issued<CheckEvidence>` (`payload`, `source_context`). Both keep their builders and accessors. Each `from_*` constructor of the checks fills a private `CheckFields` and issues it: the `replacement` becomes the last fix, a same-span `RequiresReview` fix titled with the message, as `Finding`'s conversion made it before.
- `Finding` is `{ diagnostic: Diagnostic, data: Option<FindingData> }` with `Deref` to the diagnostic. Its two `From` impls are one, `impl<E: IssuerEvidence + Clone> From<Issued<E>> for Finding`; `IssuerEvidence` is implemented for the two evidence types and picks the `FindingData` variant. The policy's own `Fix` is gone in favour of `CodeFix`. `retired_api_gate` rejects `tcl_lsp_core::diagnostic_policy::{Producer, Fix}`.
- `rg 'pub struct Diagnostic\b' rust/` finds one definition, `rust/tcl-model/src/diagnostic.rs`.

Departures from the design:

1. The evidence is typed per producer (`AnalyserEvidence`, `CheckEvidence`) rather than one `Evidence` enum, so `FindingData::Analyser` and `FindingData::CompilerCheck` each hold their own `Issued<_>` and no consumer matches on a variant that cannot occur.
2. `Producer` moved to `tcl-model` whole, with the non-compiler producers, because the merged `Diagnostic` names it.
3. W201 reports two same-span review fixes, not the design's one: the check's own "Rewrite with `file join`" fix and the replacement fix. That is what `Finding` reported before 277, so the surfaces see no change; folding them is a user-visible change for a later item.

## As built (P4)

- Golden diff, base `ca9be836aa` (`origin/work` when P2 was captured, without P3) against the P3 tree, both captured with the same script and `TCL_LIBRARY` unset: no difference, and the design lists none, so the allow list is empty.
  - CLI: 5,155 lines, byte-identical: `diag` and `lint` per file under `auto`, `f5-irules` and `tcl8.4` and per Jim row (23 files) under `jim`, `validate`'s files with errors, and each run's exit status.
  - MCP: 9,956 lines (four tools per file and dialect), byte-identical. 48 are timeouts on both sides: every tool on the four raw-encoding files (`s04-invalid-utf8`, `s05-latin1`, `s07-utf16le`, `s08-surrogate-bytes`) under `auto`, `f5-irules` and `tcl8.4`. The first complete MCP capture, with one server per dialect and a 30-second limit, differed on 78 rows: 71 only in source-advice tokens and `implementation:N` ids and 7 in a timeout on one side only; all 78 were byte-identical when rerun in fresh servers, which is why the script now starts one per file.
  - LSP: 1,644 rows (`publishDiagnostics` and `codeAction` for each file), none failed. 46 rows differed: 15 `publishDiagnostics` rows only in source-advice tokens and 31 `codeAction` rows in which actions were offered. Rerun with a fresh server per file on its row, all 46 files were byte-identical between base and head, and each side's full capture matched that run on 15 and 16 of the 31 `codeAction` rows, so the differences come from the shared server (item 562), not from 277.
  - The base and head binaries were built at `ca9be836aa` and at the P3 tree with the same profile; captures ran with `TCL_LIBRARY` unset. The CLI capture predates the script's MCP and LSP changes, whose CLI path is unchanged.
- Ledgers: no manifest changed, so `deny.toml`'s wrappers and the lockfiles are unchanged; `crate-layer`, `retired-api-gate` and `diag-emission-check` pass (the emission gate matches codes at construction sites, so it has no owner rows naming the old types); `module-layers` is regenerated (P3: `analyser::types → registry_invocation` 37 to 36).
- `cargo xtask test-cleanup --check` fails at base already, on 60 modules. 277 grows the counts of five test modules (four of them not in the base list), all from name collisions in the heuristic: the tests read public fields and call public methods (`Issued::evidence`, `CheckEvidence::payload`, `AnalyserEvidence::subject`, `Diagnostic::producer`, `Vec::push` on `fixes`) whose names a private field or method elsewhere in the same crate also has (for example `evidence` in `tcl-lsp-core`'s `call_hierarchy/logical_source.rs`, `payload` in its `check_payload.rs`, `push` in its `declaration.rs`, `producer` in `tcl-compiler`'s `analyser/scope/constant_values.rs`). The ledger is not rewritten, since `--write` refuses while the base growth stands; item 499 records these rows.

## Item 499 (P3)

See the plan's item-499 bullet for 277. In short: `compiler_check_replacement_becomes_a_same_span_fix` is replaced by `compiler_check_finding_reports_its_diagnostic_and_keeps_the_issuer`; `run_all_checks_reports_w201_path_concat` asserts the two review fixes in place of `replacement`; the `replacement.is_none()` assertions became assertions on `fixes`. The test-cleanup heuristic counts five 277-touched modules as grown by name collision only (above).

## Checks at close (P3 tree, `2e1941cd54`)

- Workspace clippy `--all-targets -D warnings`: clean.
- `make xtask-gates`: 48 of 50 (`registry-axes`, item 558; `file-sizes`, `clock.rs`; both at base).
- `tcl-lsp-core` unit tests for `diagnostic_policy`, `check_payload` and `diagnostic_subject`: 48 passed.
- `-it` failure sets compared by failing test name with P1's runs: `tcl-compiler-it` 1,577, `tcl-codegen-it` 108, `tcl-vm-it` 59 and `tcl-lsp-core-it` 1,365, each the same set as at P1 (`fd49f7e578`). `tcl-lsp-server-it` 36: the P1 flake `navigation_public::workspace_symbol_finds_a_symbol_in_an_unopened_indexed_file` passes, and `preview_tickets_e2e`'s `document_features::a_pack_declared_configuration_member_declares_no_method` fails here only. It fails alone three times out of three, and the base binary built at `ca9be836aa` gives the same outline for its pack and document, so it is not 277's; it is item 561.
- `tcl-mcp` and `tcl-cli` `check_payload` wire tests: pass.
- `tcl diag --dialect jim` still panics on `name-validation/p03-ensemble-empty.tcl` at the P3 tree (item 560).

## Left for later

- Item 560: `tcl diag --dialect jim` panics on five corpus files; `DIALECT_ROWS` keeps `jim` to its rows until it is fixed.
- Item 561: the `preview_tickets_e2e` configuration-member test, failing at base's binary too.
- Item 562: the LSP capture's dependence on the files a row's server opened before; until it is fixed, rerun the files a diff names with a fresh server each before reading a difference as a change.
- W201's two same-span review fixes could become one; that changes user-visible output, so it needs its own item and an allow-list line.
