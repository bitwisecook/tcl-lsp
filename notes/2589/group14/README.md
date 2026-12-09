# #2589 — group 14

Owner: group 14 agent. Fresh debug server built from rust 79857da2 (+ the #2584 lens-only change), LSP 0-based.

## Exact source (exact.tcl), References at `method StartBrowser` (1:11)

`--language-id tcl8.6` and `tcl9.0` (also a `# tcl-lsp: dialect=tcl9.0` directive) give the same three locations:
1:11 decl, 9:37 (`namespace code {my StartBrowser …}`), 10:22 (`[self object] StartBrowser`).
Missing: 5:30 `[list [self] StartBrowser …]`, 6:57 `[list [self object] StartBrowser]`, and under 9.0
7:… `callback StartBrowser`, 8:… `mymethod StartBrowser`.

## Oracle (oracle.tcl; tclsh 8.6.18, 9.0.5, 9.1.0 agree)

For the reporter's uppercase (unexported) `StartBrowser`, `[list [self] M]`, `[list [self object] M]` and even the
direct `[self object] M` all fail when run: `unknown method "StartBrowser": must be destroy, go or start`.
`callback M` / `mymethod M` (9.0, 9.1) reach the unexported method. For an exported `start`, every form runs.

So the two list-built positions are correctly not references for the exact uppercase source. With the method
renamed to `startBrowser` (exported) both list forms are counted on 8.6 and 9.0 (5:30, 6:57).

## Remaining gap

Under 9.0 a `callback`/`mymethod` builder counts only when its value reaches a registry callback slot directly
or through one stored variable consumed later (slot-stored.tcl: `after 10 [callback SB a]` 3:27 and
`set cb [mymethod SB b]; after 10 $cb` 4:25 count; `set cb2 [callback SB c]; return $cb2` does not).
Definition at the unconsumed or returned builder word returns 0 locations. The builder can only name a method
of the current object, so its method word is a reference wherever the value goes.

8.6: `callback` is never counted (9.0+ only). `mymethod` resolves through the registry's Tcllib `oo::util`
route; tclsh 8.6.18 with `package require oo::util` 1.2.3 runs `mymethod StartBrowser a` (ooutil86.tcl prints
`SB a`), so counting it under 8.6 follows the registry's package model.

## Fix (branch claude/group14-2589 from rust 0f9271d8)

`tcl-lsp-core/src/references.rs` `callback_targets_from_command`: a command the registry resolves (with the
dialect's authoring query) to a `BUILDS_SELF_METHOD_PREFIX` builder yields its own method word as a
`CurrentObjectInternalMethod` target, with the same `{*}` guard the slot path applies (`positions_are_literal_through(cmd, 2)`).
References, the lens, definition, prepareRename and rename all share this classification. The fix adds no
re-segmentation: the builder command is already visited through `nested_dispatch_regions_with_identities`.

## Regression (red first)

`cargo test -p tcl-lsp-server --test e2e issue2589` on unchanged rust 0f9271d8 (red-e2e.log):
9.0 refs `{(4,27),(5,25)}` vs expected `{(4,27),(5,25),(7,26),(11,25)}`; 8.6 + `package require oo::util`
refs `{(5,25)}` vs expected `{(5,25),(11,25)}`. Fresh server (red-probe.txt): lens `2 references` agreeing with refs,
definition at 11:25 and 7:26 → 0 locations.

## After (green-probe.txt, fresh server)

Lens `4 references` agrees with References (4:27, 5:25, 7:26, 11:25); definition from 11:25 and 7:26 → 2:11; rename
edits all five words. Oracle: the renamed program prints `SB c / SB d / SB a / SB b` on tclsh 9.0.5 and 9.1.0; the
old three-word rename fails on 9.0.5 with `unknown method "StartBrowser": must be …, OpenBrowser, …`.
tclsh 8.6.18 + oo::util (e2e-oracle86.tcl): `mymethod` runs (`SB d`), `callback` is `invalid command name`.

Exact source after: 8.6 → 1:11, 8:26 (`mymethod`, oo::util route), 9:37, 10:22; 9.0 → adds 7:26 (`callback`). The
uppercase list-built positions 5:30, 6:57 stay uncounted (they fail at runtime, see Oracle above).

## Gates (commit b6042341 on rust 0f9271d8)

```
cargo test -p tcl-lsp-core      -> core exit 0 (3712 passed, 0 failed)
cargo test -p tcl-lsp-server    -> server exit 0 (2476 passed, 0 failed)
make rust-check                 -> rust-check exit 0
make prep-pr                    -> prep-pr exit 0
```

PR: https://github.com/bitwisecook/tcl-lsp/pull/2802 (head b6042341). Performance note recorded separately as P68.

## Merge (2026-12-09)

PR #2802 merged at 2026-12-09T00:49:40Z: merge commit b91eb085 is an ancestor of origin/rust, and so is the
product head b6042341 (`git merge-base --is-ancestor`). Exact-head Codex review on b6042341 had no findings;
all required checks passed. Issue #2589 closed as completed (labels bug, compiler, lsp).
