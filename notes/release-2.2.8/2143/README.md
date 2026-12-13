# #2143 factory-made procedures

GitHub and the tracker showed no active owner on 2026-12-13. A clean build of rust `d3f6e2d34` in the issue worktree supplied both binaries. The [fresh baseline](fresh-baseline.tsv) covers seven fixtures on the five pinned profiles. Both diagnostic surfaces agree after converting coordinates. The [native results](tcl-results.json) cover the same fixtures on Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.4, 9.0.5 and 9.1.0.

- The [reported factory](exact.tcl) prints `8080` on all six Tcl releases. W214 stays anchored at the factory call (CLI 4:1, LSP 3:0) and the child call stays free of W123. Hover and definition on that call return no result on all five profiles.
- The [braced factory](braced-body.tcl) prints `hi` on all six Tcl releases. W123 fires at CLI 3:7 and LSP 2:6 on all five profiles, and neither editor request finds the procedure.
- The [redefinition control](redefined-child.tcl) prints `8080` and `9090` in that order on all six Tcl releases. The first call draws W123 at CLI 5:7 and LSP 4:6. Both call sites lack hover and definition.
- The [before-factory](call-before-factory.tcl), [deleted-child](deleted-child.tcl), [math-function](math-function.tcl), and [unrelated-command](unrelated-command.tcl) controls raise in all six Tcl releases and retain W123 on all five profiles.

From the issue worktree, build with `cargo build --locked -p tcl-cli -p tcl-lsp-server`. Execute each fixture by file name from this evidence directory with each reference Tcl interpreter. For each product profile, run the probes from the worktree and position the editor requests on the command head. The TSV records the position for each request.

```sh
probe=.claude/skills/tcl-probe/tcl_probe.py
python3 "$probe" diag "$path" --tcl-bin "$CARGO_TARGET_DIR/debug/tcl" \
  --dialect "tcl$release" --show-suppressed --require-fresh --json
python3 "$probe" lsp diagnostics "$path" --server-bin "$CARGO_TARGET_DIR/debug/tcl-lsp-server" \
  --language-id "tcl$release" --settle --require-fresh --json
python3 "$probe" lsp hover "$path" "$line" "$column" --server-bin "$CARGO_TARGET_DIR/debug/tcl-lsp-server" \
  --language-id "tcl$release" --settle --require-fresh --json
python3 "$probe" lsp definition "$path" "$line" "$column" --server-bin "$CARGO_TARGET_DIR/debug/tcl-lsp-server" \
  --language-id "tcl$release" --settle --require-fresh --json
```

## Release disposition

Deferred pending per-declaration source and binding-lifetime records for the procedures a factory creates. `specialise_factories` currently registers the template form in the compilation unit. The record carries the whole factory call span, lacks a body source span, and is stored under the qualified name so a later declaration replaces it. `settle_w123_materialised_procs` already checks invocation binding and lifetime, but can see only the surviving procedure record. The editor's `ProcDef` needs the name and body spans for the particular declaration visible at the call. The redefinition control demonstrates the need to retain both declarations. The braced-body path also needs to register a declaration from its existing body representation. Publishing the current name-keyed map to the editor would preserve the first-call failure and could send navigation to the second declaration.
