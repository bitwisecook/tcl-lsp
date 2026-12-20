# CLI baseline for the closed workspace-entry proof

Built the CLI at synced PR head `78c3e0c04031d924e07b1c30e7a1f950b2e50f3f`. Generated the six workspaces from chunk 01's [portable replay](../../../../release-2.2.8/c221/workspace-replay.py). Ran `tcl_probe.py diag --require-fresh --show-suppressed --code W220` on each workspace across all five pinned Tcl dialects. The ordinary control had `main.tcl` as the only explicit CLI input. Each inherited run gave both `main.tcl` and `driver.tcl` as CLI inputs.

The ordinary control had one W220 on every dialect. The direct, substituted and deferred-procedure drivers gave no W220. The alias and stored-eval drivers each gave one erroneous W220 on `main.tcl` on every dialect. That agrees with the independent [settled LSP baseline](../../../../release-2.2.8/c221/repros/inherited-substitution/exact-15aaff049/) and the [exact review](https://github.com/bitwisecook/tcl-lsp/pull/3217#discussion_r4993467160).
