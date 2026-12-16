# #2914 Local procedure calls after a package load or namespace import

The [original report](repros/original.tcl) loads Tcltest, imports its commands, declares `Make` and calls it before reading `$absent`. Fresh exploratory products from the Tk worktree at `b3ff828f8` omit W210 on all five Tcl profiles.

| Fixture | W210 in CLI and settled LSP | CFG on the Tcl 8.6 profile |
| --- | --- | --- |
| [Original](repros/original.tcl) | Absent | Unseen call at 4:1 |
| [Tcltest without an import](repros/package-only.tcl) | Absent | Unseen call at 3:1 |
| [Locally registered package](repros/literal-registered-package.tcl) | Absent | Unseen call at 4:1 |
| [Local glob import without a package](repros/import-only.tcl) | Absent | Unseen call at 4:1 |
| [Local procedure alone](repros/local-only.tcl) | CLI 3:6 and LSP 2:5 | No unseen call |
| [Builtin substitution](repros/builtin-substitution.tcl) | CLI 5:6 and LSP 4:5 | No unseen call |

All 30 W210 comparisons agree between CLI and settled LSP. Tcl 8.4.20, 8.5.19, 8.6.16, 8.6.18, 9.0.4, 9.0.5, 9.1b0 and 9.1.0 each exit 1 with `can't read "absent": no such variable` and empty stdout for all six fixtures. The package-only and import-only variants each reproduce the gap. The locally registered package supplies its own loader, and the import-only control exports only `decoy` from the source namespace. [Product comparisons](repros/diagnostics.json) [48 Tcl transcripts](repros/native.json)

Run each fixture in a separate LSP workspace and wait for settled diagnostics. For the CLI and CFG use the following commands on a fresh build, repeating the diagnostic check on all five profiles.

```sh
python3 .claude/skills/tcl-probe/tcl_probe.py diag "$fixture" \
    --tcl-bin "$CARGO_TARGET_DIR/debug/tcl" --dialect tcl8.6 \
    --require-fresh --show-suppressed --json
"$CARGO_TARGET_DIR/debug/tcl" explore --dialect tcl8.6 \
    --show ir,cfg --text --no-colour "$fixture"
```

The dedicated `codex/audit-2914-import-proc` worktree starts at `rust` `f95c03d89`. Its fresh baseline also covers the report's direct call, exact import, no-export glob import and declaration-before-import variants. The affected proof is the command binding at the call following the literal `proc` definition. [GitHub report](https://github.com/bitwisecook/tcl-lsp/issues/2914)
