# #2946 document stub comment roles

[C192](../../findings.json) follows the [#2365 stub-body fixture](../2365/group13/c6-declared-body.tcl). The document declares the body of `wrapper` as a script. W115, next-line suppression and the comment action should follow that script role. A declared value argument should stay data.

From [repros](repros), run `tclsh8.6 runtime.tcl stub-comments.tcl` and repeat with the [suppressed case](repros/stub-comments-suppressed.tcl), the [builtin body](repros/registry-comments.tcl) and the [value argument](repros/stub-data.tcl). Tcl 8.4.20, 8.5.19, 8.6.16, 8.6.18, 9.0.4, 9.0.5, 9.1b0 and 9.1.0 each print `visible` for the three script cases and `data` for the value case. All 32 executions exit 0 with empty stderr.

The fresh product replay should check CLI diagnostics with `--require-fresh --show-suppressed`, settled LSP diagnostics and the action at each continued comment. The shown cases should offer the action. The suppressed and value cases should offer none. The fresh product replay is pending.

The exploratory `fb95256f8` build from the #2943 worktree matched CLI and settled LSP in all 32 cases. Both surfaces omit W115 in the declared script. The unapplied suppression has no W115 finding and the editor offers no conversion for the unmarked script. The builtin script offers the conversion at the expected range. The declared value stays clear. Sixteen of the 32 outcomes match the intended diagnostic and action behaviour. The issue still needs its own fresh build and fail-first regression.

The fresh frame-alias build `b5500b1a4` repeats the 16 missing declared-script outcomes and preserves the 16 registry and data controls. All 32 Tcl executions of the original fixtures exit 0. The converter is offered for the catalogue-backed body in all eight reference rows, and the original and converted scripts agree in stdout, stderr, Tcl `source` result and exit status in all eight. This replay includes both the displayed and suppressed positions from `--show-suppressed` and waits for settled LSP before requesting the action.

The compiler's document-aware comment walker already reads stub script roles. W115, line suppression and the comment action still enter through the registry-only wrapper. Use the existing document command surface at those call sites. The current action and finding each construct replacement text, so compare their indentation and CRLF controls when sharing the existing finding's edit.

The dedicated `codex/audit-2946-stub-roles` worktree starts at `rust` `91bc60a18` with three tests staged in `code_actions_depth.rs`. They check W115 and the exact edit in the declared script role, the next-line suppression marker in that role, and the existing opaque value case. Its fresh baseline and fail-first run are queued while #2945 uses the shared build target.
