# Item 294 — compiler explorer dependencies

[Plan](../../plan.md) · [Design](../../../../design/workspace/294-explorer.md)

The CLI, language server, and browser each supply the command facts used by
the explorer pipeline. The editor keeps the retained document input for a bound
request. Standalone requests use the session's current registry. The browser
host retains its existing loader for shipped vendor packs and the Jim surface.

The native CLI supplies interpreter-backed disassembly for the original and
optimised explorer views and for `tcl dis`. Other hosts use static emission.
The explorer consumes bytecode and WASM through `tcl_codegen::api`.

## Verification

- `cargo tree --locked -p tcl-explorer -e normal` excludes `tcl-vm`,
  `tcl-spectcl`, `tcl-compile`, `tcl-spec-hooks`, `tcl-engine-tclvm`,
  `tcl-lsp-core`, `tcl-bigip`, and `tcl-catalogue`. The source uses
  `tcl_codegen::api` for all emitter references.
- The standalone explorer tree went from 91 to 81 packages, with workspace
  packages falling from 35 to 30. The browser host went from 336 to 335
  packages (274 to 273 workspace packages). Its raw release WASM module
  went from 30,030,201 to 30,028,540 bytes.
- `make explorer-wasm` built both revisions and the externref table grew
  in both. Chromium loaded each build through the shipped worker and
  returned byte-identical JSON for eight inputs using five Tcl profiles,
  Jim, iRules, and a Vivado script.
- All 156 `tcl dis` outputs matched the pre-change binary on the shared
  39-file comparison corpus and four Tcl dialects. For `tcl explore`,
  all 23 inputs matched on the IR, CFG, bytecode, and WASM text and JSON
  views, including the optimised views. The inputs were the
  `samples/tcl` files, the explorer demo under five additional dialects,
  and single iRules, Vivado, and live-procedure cases.
- Complete CLI output varies on repeated runs. Both the unchanged baseline
  pair and baseline-to-candidate pair differed in 21 of 46 files. Comparing
  unordered optimiser, liveness, dataflow, and method-instance rows leaves
  the same liveness and dataflow sections in `12_safe_on_uninit.tcl`
  variable on both pairs. Sixteen repeats on each binary reproduced every
  candidate liveness variant in the baseline.
- `cargo test --locked -p tcl-explorer -p tcl-explorer-it --no-fail-fast`
  reported 135 passes and seven failed assertions. The exact base CLI
  reproduced the seven observable outcomes on their inputs, including the
  AOT premise list, Tk numeric route, SCCP selection and completion rows,
  and the top-level store opcode.
- The CLI's `explorer_gui` filter reported three passes and two failures.
  The selected-fact renderer produced identical text with the base
  compiler. The stubbed GUI timed out at the same readiness assertion with
  the base payload. The real compiled browser worker passed separately.
- The root and three affected host lockfiles were refreshed. All host
  lockfiles resolved with `--locked`.
- `cargo xtask crate-layer --write` refreshed the generated bans and passed.
  The full drift batch reported 48 of 50. Its KCS-link failure came from an
  invalid item 650 fragment in the item 291 handover. The fixed link passed
  the focused KCS check. The outstanding `memo-type` failure is the
  existing `rust/tcl-mcp/src/bigip.rs` `EVENTS:LazyLock` row from item 293
  (one site, zero allowed), a cache follow-up for item 495.
- The LSP public test `compiler_explorer_commands_check_the_open_source_revision`
  passed with both the bound and standalone views and both stale-revision
  refusals. It ran with
  `cargo test --locked -p tcl-lsp-server-it --test commands_public compiler_explorer_commands_check_the_open_source_revision`.
- The dependency tree verifies the SpecTcl edge removal. The optional
  warmed rebuild measurement remains open after stopping its cold priming
  build. Workspace Clippy remains part of the end-of-stage pass.
