# #973 Deleted rename target remains visible in the editor

Fresh CLI and settled LSP from `b4b4b817b`, based on `rust` `f95c03d89`, disagree on [the moved builtin fixture](../2065/repros/qualified-command-move-control.tcl) under all five Tcl profiles. The CLI emits W123 at 8:18 after the qualified deletion. Settled LSP omits W123 at 7:17. On Tcl 9.0, hover and definition at that call still reach the deleted procedure `::n::builtin_format` at line 5.

All eight pinned Tcl releases print `7` from the moved builtin and `local` from its replacement. [The caught error fixture](repros/caught-command-error.tcl) then prints `1` and `invalid command name "builtin_format"`, followed by `replacement` from the restored global slot. All eight runs exit 0 with empty stderr. [The local procedure control](repros/deleted-local-proc.tcl) omits the earlier move. Both products retain W123 at that deleted call on all five profiles.

Run `python3 .claude/skills/tcl-probe/tcl_probe.py diag FILE --tcl-bin /path/to/tcl --dialect tcl9.0 --require-fresh --show-suppressed`. Open the same file in an isolated LSP workspace and wait for settled diagnostics. Query hover and definition inside `builtin_format` on line 8. Run `tclsh9.0 repros/caught-command-error.tcl` for the native error and restoration control. The issue belongs to the editor's settled command resolution and deleted-name diagnostics. [Reopened issue](https://github.com/bitwisecook/tcl-lsp/issues/973#issuecomment-7758388426)

The index stores the procedure and the preceding rename in separate rows. Its live procedure view checks command retirements. The live link mask gates imports and includes ordinary rename links without a creation offset. The shared editor call lookup consumes both views. [Index implementation at the baseline](https://github.com/bitwisecook/tcl-lsp/blob/f95c03d899c0422caf9a1f0f64c6c67dec507401/rust/tcl-lsp-core/src/workspace_index.rs#L2925)

The [same-slot recreation control](repros/rename-target-lifetime.tcl) adds a new procedure after the failed call. Every Tcl pin prints `7`, `local`, `1`, the caught invalid-command message, `revived` and `replacement`, with exit 0 and empty stderr. [Eight transcripts](repros/rename-target-lifetime-native.json)

The dedicated `codex/audit-973-command-lifetime` worktree starts at `rust` `f95c03d89`. Commit `3d9a275b4` adds the workspace-link and settled-editor regressions before the implementation. The index control covers an active rename target, its destruction and a new rename into the same slot. The editor reproduces the exact moved-builtin fixture and checks the missing W123, definition and hover. The dedicated fresh run follows the active structural checks.

Run `cargo test --locked -p tcl-lsp-core --lib renamed_command_link_lifetime_follows_its_destination -- --nocapture` and `cargo test --locked -p tcl-lsp-server --test e2e deleted_rename_target_keeps_w123_in_the_settled_editor -- --nocapture`.
