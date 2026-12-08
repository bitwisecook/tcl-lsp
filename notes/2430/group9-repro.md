# #2430 — group 9 reproduction (2026-12-08)

Base: `origin/rust` 79857da2. Worktree `/home/user/wt-2430`, branch `claude/group9-2430`,
`source scripts/dev/agent-build-env.sh` (target `/home/user/wt-2430/target`).
Build: `cargo build -p tcl-cli -p tcl-vm-cli -p tcl-lsp-server --bins` (binaries 21:04 UTC).

## Archived drafts

`patches/2430/candidate.patch` (base 56471ee98, worktrees.tsv row 55) changes
`ConstSubstCtx::availability` from `&ResolvedContext` to `SurfaceQuery` and wires it into codegen
(`codegen/values.rs`), SCCP (`value_transfer.rs`) and the analyser (`analyser/handlers.rs`).
Its tests: codegen unit `value_fold_respects_subcommand_availability`, VM e2e
`string_substitution_uses_the_release_subcommand_surface`, CLI
`opt_does_not_propagate_the_result_of_an_unavailable_subcommand`. Not applied blind: current rust
still passes `availability: None` at those three sites and `&ResolvedContext` at the two optimiser
sites, so the shape is reviewed against current code below.

## Witnesses

exact.tcl `puts [string cat a b c]`; reverse.tcl `puts [string reverse abc]`;
vm.tcl:
```tcl
set sub cat
puts [list [catch {puts [string cat a b c]} static] [string match {*"cat"*} $static]]
puts [list [catch {puts [string $sub a b c]} dynamic] [string match {*"cat"*} $dynamic]]
puts [list [catch {string cat a b c} direct] [string match {*"cat"*} $direct]]
```
sccp2.tcl:
```tcl
proc p {} {
    if {[catch {set x [string cat a b c]}]} {set x abcdef}
    set y [string length $x]
    return $y
}
puts [p]
```

## tcl opt --profile full --dialect tclX (fresh) vs pinned tclsh

`optcmp.py target/debug/tcl FILE` runs original and rewritten source under the matching tclsh and
compares stdout, stderr and exit. exact, reverse, sccp and sccp2: SAME on 8.4.20, 8.5.19, 8.6.18,
9.0.5, 9.1.0. The exact O129 fold declines under 8.4/8.5 (fixed earlier, unit test
`o129_declines_a_string_subcommand_the_release_lacks`). The SCCP rewrite of the sccp witness under
8.4/8.5 propagates `set y 3` / `return 3` after the raising `set x [string cat a b c]`, which stays,
so the rewrite is unreachable rather than observable.

## TclVM (fresh `target/debug/tclvm --tcl-version X`) vs tclsh — REPRODUCED

| witness | release | tclvm | tclsh |
| --- | --- | --- | --- |
| exact | 8.5 | `abc` exit 0 | `unknown or ambiguous subcommand "cat"…` exit 1 |
| vm | 8.4, 8.5 | `abc` / `0 0` / `1 1` | `1 1` / `1 1` / `1 1` |
| sccp | 8.4, 8.5 | `0` / `3` | `1` / bad option or unknown subcommand message |
| sccp2 | 8.4, 8.5 | `3` | `6` |
| all | 8.6, 9.0, 9.1 | agree | |
| reverse | 8.4 | agrees (error) | |

The VM codegen value fold (`CodegenCtx::try_emit_constant_fold`, `codegen/values.rs:88`) passes
`availability: None`; `CommandRegistry::resolve_call` selects a subcommand without consulting its
surface, so an unavailable subcommand folds.

## Fix (branch claude/group9-2430)

Owner: the shared fold engine `ConstSubstCtx::fold_at_depth` (`rust/tcl-compiler/src/const_subst.rs`).
`resolve_call` already gates the command by `registry.own_surface_query()`; the fix applies that
same query to the selected subcommand (`sub.surface.or(spec.surface)`, the registry's inheritance
rule), so every consumer compiling with a release registry declines it: TclVM bytecode
(`registry_for_profile`), `tcl opt` SCCP and O129, `tcl dis`, explorer, analyser. The existing
`availability` context stays for profile-less registries. The archived candidate's type change to
`SurfaceQuery` and the three call-site edits are not needed: every production codegen and SCCP
consumer already holds a release registry.

Tests, each watched failing first:
- `tcl-vm-cli/tests/script_errors.rs::a_string_subcommand_the_release_lacks_raises_rather_than_folds`
  runs the `tclvm` binary on all five releases. Before: 8.4 `("3\nabc\n0\nabc\n0\ncba\n0\n")`
  against tclsh `("6\n1\n1\n1\n")`. After: passes.
- `tcl-cli/tests/value_transfers_cli.rs::opt_does_not_propagate_the_result_of_an_unavailable_subcommand`
  (archived draft). With the fix stashed it fails with `set y 3`; with the fix it passes.
- `const_subst::tests::a_release_registry_declines_a_subcommand_its_release_lacks` (unit, nested
  `list [string cat …]` included).

Fresh product checks after the fix (binaries 21:17 UTC):
- `optcmp.py target/debug/tcl` on exact, reverse, vm, sccp, sccp2, surface: 30/30 SAME (stdout,
  stderr, exit) on 8.4.20, 8.5.19, 8.6.18, 9.0.5, 9.1.0.
- `tclvm --tcl-version X` against `tclshX` on the same six witnesses: 30/30 SAME (stdout+stderr+exit).
- `tcl opt --dialect tcl8.5 sccp.tcl` keeps `set y [string length $x]` / `return $y`; 8.6 still
  folds to `set x abc` / `set y 3` / `return 3`.
- `tcl_probe.py diag --require-fresh --show-suppressed` and `lsp diagnostics --settle
  --require-fresh` on lsp85.tcl (`# tcl-dialect: tcl8.5`): both report only W002 at 1-based 3:12
  (0-based 2:11), unchanged from before.

## Gates and PR (2026-12-08)

Suites on base 79857da256 (`source scripts/dev/agent-build-env.sh`, one cargo command at a time;
logs `scratchpad/2430/test-*.log`):
- `cargo test -p tcl-compiler`: 10522 passed, 0 failed, 6 ignored.
- `cargo test -p tcl-cli`: 349 passed, 0 failed.
- `cargo test -p tcl-vm-cli`: 40 passed, 0 failed.
- `cargo test -p tcl-vm`: 1033 passed; 5 failed, all in `cross_version_vars_e2e` at line 113
  (`index_and_split_use_the_legacy_supplementary_byte_units`,
  `regexp_matches_and_returns_indices_in_the_release_units`,
  `string_search_addresses_the_runtime_units`, `string_replace_splices_release_units`,
  `tcl86_indexed_surrogates_survive_string_and_list_round_trips`). They are tclsh oracle rows
  that read the piped script in the system encoding: with LANG/LC_ALL unset tclsh 8.4–8.6 count
  bytes. `LANG=C.UTF-8 LC_ALL=C.UTF-8 cargo test -p tcl-vm --test cross_version_vars_e2e`:
  43 passed. Independent of this change (C161).
- `make rust-check 2>&1 | tee /tmp/rust-check-claude-group9-2430.log`: exit 0 (the VSIX
  `ERROR:` lines are expected-failure fixtures of the passing stale-source contract).
- `make prep-pr 2>&1 | tee /tmp/prep-pr-claude-group9-2430.log`: exit 0.

Commit 58de4b1c1d replayed onto rust ad097fb368 as 024a078eae (upstream's 5 commits touch none of
this change's files beyond appending to `script_errors.rs`; no conflict). Pushed
`claude/group9-2430`; PR #2803 into rust. CI covers the replayed head.
