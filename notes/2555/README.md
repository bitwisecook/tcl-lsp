# #2555 — false W103 / T100 on `open [file join [file normalize …] name]`

Owner: group 10 agent (session_017u5g3Jg3KYPEPDptkwNyZs). Branch `claude/group10-2555` from `origin/rust` 0f9271d8.

## Baseline (fresh debug build of rust 79857da2 + the #2382 folding change, which does not touch this path)

```
python3 .claude/skills/tcl-probe/tcl_probe.py diag --require-fresh --show-suppressed exact.tcl
binary   target/debug/tcl  mtime 2026-12-08T21:26:56Z  fresh
exact.tcl  auto  7:12  6:11  warning  W313  file mkdir with normalised path ($targetdir) — verify it stays within the intended directory …
exact.tcl  auto  8:1   7:0   warning  T100  Tainted variable $targetdir flows into open; possible code injection
```

The reported W103 is already gone (`refine_w103_paths`). T100 reports the same impossible pipeline on line 8.
W313 on line 7 is expected (the issue accepts it).

## Oracle (`oracle.log`)

- `exact.tcl` runs and writes `grill/foo_bar.txt` (`foo bar`) on 8.4.20, 8.5.19, 8.6.18, 9.0.5, 9.1.0.
- `tilde.tcl` with `HOME='|echo pwned'`: 8.4 `file normalize ~` → `|echo pwned` (pipe-capable);
  8.5/8.6 → `/cwd/|echo pwned`; 9.0/9.1 → `/cwd/~`. `file normalize ""` → `""` everywhere.
- `join.tcl`: `file join [file normalize ""] "|echo hi"` → `|echo hi` and `file join "|echo hi" out.txt` →
  `|echo hi/out.txt` on every release, so the base must be normalised and the later components literal.

## Cause and owner

W103's proof (`refine_w103_paths`, security.rs) was private to the analyser. The taint engine's T100 sink filter
for `open` (`emit_sink_warnings`, taint.rs) had no equivalent, and the lattice cannot express it: `file join`
clears `PATH_NORMALISED` (`shape_unproven`) and stamps only `PATH_JOINED`.

## Fix (branch claude/group10-2555, commit 2ae4873f on rust 0f9271d8)

- `tcl_registry::taint::opens_command_pipeline`: the registry gate W103 used inline (OPENS_CHANNEL and not
  TAINT_SOURCE), now shared.
- `value_shapes::pipe_free_channel_path`: the W103 proof (a `file normalize` word, `$var` holding one, or a
  `file join` of such a base with literal `[A-Za-z0-9_.-]` components; nothing on 8.4), parameterised by how a caller
  reads a `[cmd …]` transform and a normalised variable.
- `refine_w103_paths` calls it with the analyser's head identities and reaching assignment (behaviour unchanged).
- `emit_sink_warnings` skips T100 for a pipeline opener whose fileName is proven pipe-free, reading a normalised
  variable from the taint lattice (`PATH_NORMALISED` on the use's version).
- KCS: T100 page explains the `open` case; W103 links T100.

## Red / green

- Red with the four product files at rust 0f9271d8 and the new tests (`red-cli.log`):
  `cli::diag_trusts_a_normalised_open_path_from_8_5` fails `tcl8.5 T100 … ["T100 Tainted variable $d flows into open; possible code injection"]`;
  `red-unit.log`: `normalised_file_path_2555` and `tcl84_keeps_open_warning_after_normalisation_2555` fail on T100.
- Green with the fix (`green.log`): unit 18 passed, CLI test passed.
- Fresh CLI probe (binary mtime 22:05:43Z): exact.tcl → only W313 7:12. Settled LSP (`tcl_probe.py lsp --require-fresh
  --settle diagnostics`): exact.tcl → only W313 7:12 (0-based 6:11); `tcl84.tcl` (`# tcl-dialect: tcl8.4`) keeps T100
  3:1 and W103 3:13.

## Gates and PR

- `cargo test -p tcl-registry` 1469 passed (1m03s), `-p tcl-compiler` 10522 passed (5m20s), `-p tcl-cli` 349 passed
  (13m09s), one at a time (`/tmp/test-*-group10-2555.log`).
- `make rust-check` first failed on `cargo fmt` (a stray comment line at the top of security.rs from the edit, and
  three long lines) and then on clippy `needless_borrows_for_generic_args` (the two closures passed to
  `pipe_free_channel_path` are Copy); both fixed by amendment, neither changes behaviour. Third run passed (7m23s).
- `make prep-pr` passed (3m37s), clean tree.
- Pushed `claude/group10-2555` at df1e6157 (base rust 0f9271d8); PR #2812 into rust.

## Review on PR #2812 (Codex P2, comment 4848853607)

The T100 filter (`taint.rs` `channel_path_is_pipe_free`) asked the registry for the transform of the nested head by
its spelling, so `proc file {sub path} {return $path}; set raw [gets stdin]; open [file normalize $raw] w` lost
T100 though the user proc passes the tainted path through. W103's adapter already resolves the head through the
document realm (Rebound → spec ""), so only T100 was wrong.

Fix (local commit c7ea033d on the PR branch, to be pushed as a new commit): `SinkCall` carries `NestedHeads`
(the calling namespace's shadowed builtins, the realm the statement scan holds, and the call's offset); the
transform asks `NestedHeads::resolve` first and declines a head a user proc shadows or the realm rebinds; the
branch-condition sink path has no resolution and declines. Tests: `release_diagnostic_reports::
normalised_file_path_2555` (global and namespace `proc file` keep T100) and `cli.rs::
diag_trusts_a_normalised_open_path_from_8_5` (a replaced `file` keeps W103 and T100 on all five releases).
The diag path's realm is `CommandBindingRealm::none()`, so an `interp alias {} file {} myproc` without a proc is
still read by spelling there, as every nested word taint already is; not widened here.

`cargo-deny` failed on df1e6157 for the serde yank (C170), not this change; one PR comment says so.

### Review fix evidence (pushed 32ffff92, then the test fix below)

- Red: `review-red-cli.log` (fresh binary from `taint.rs` of df1e6157): both repros report W103 and no T100;
  `review-red-test.log`: `cli::diag_trusts_a_normalised_open_path_from_8_5` fails at `tcl8.5 T100` for the
  replaced-`file` source. `shadowed-file-oracle.log`: tclsh 8.4–9.1 each start a pipeline (`pid` lists 1
  process) when the script reads `|cat >/dev/null`.
- Green (fresh `tcl` 23:27:23Z, `tcl-lsp-server` 23:26:29Z): `shadowed-file.tcl` reports T100 at 1-based 3:1
  in CLI and settled LSP (CLI also W103 3:13); the CLI test passes.
- The first namespace repro and unit-test case read `[gets stdin]` inline. T100 reports a tainted *variable*, so
  that form had no T100 before #2555 either. The repro now uses `set raw [gets stdin]`; fresh CLI then reports
  T100 + W103 with the namespace `proc file`, and nothing on tcl8.6 without it. The unit-test case was corrected
  in a follow-up commit (the first was already pushed).
- First compile of the fix failed (`map_or_else(CommandBindingRealm::none, …)` fixed the closure's return to
  `'static`); replaced with a `match` before the push.
- 3b36db52: `cargo test -p tcl-compiler` 10522 passed (6m17s), `-p tcl-cli` 349 passed (13m34s). `make rust-check` then
  failed on clippy `too_many_lines` (emit_statement_warnings 106/100, from the realm match and the extra argument).
  14c042f1 passes `SinkWarningContext` whole to `emit_resolved_statement_warnings` and picks the realm with
  `CommandHeadContext::identities_of` (no behaviour change); `-p tcl-compiler` 10522 passed (6m26s),
  `make rust-check` passed (7m55s), `make prep-pr` passed (3m36s), clean tree.
- Pushed 32ffff92, 3b36db52, 14c042f1 (no amend or force after the first push). Codex re-review at 3b36db52: no
  major issues. The review thread is answered and resolved; the PR body lists the review fix.
- The df1e6157 run's lsp-e2e / test-ext / rust-tests / pr-gate failures are cancelled partitions (superseded by the
  later pushes), not test failures. cargo-deny waits on #2821 (C170).

2026-12-09 03:1x: #2821 (serde off the yanked 1.0.229) merged into rust at 03:08Z; merged rust c15ee09e into the PR branch (no rebase), PR #2812 head f4c9a973.
