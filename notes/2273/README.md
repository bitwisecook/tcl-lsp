# #2273 — nested interpreter paths in `interp exists` / `issafe` (with C45)

Owner: group 2 agent.

## Ownership check (2026-12-08)

- GitHub: no assignee, no open PR, no remote branch naming 2273/interp.
- Earlier comments say "verified fixed on `work`" at 0fdfff45b0. `origin/work` is a separate line
  (15394 commits not on rust); 0fdfff45b0 is not an ancestor of `origin/rust` d7c1f7b7, and only pins witnesses there.
- Archived draft `worktrees/tcl-2273-audit.patch` (base 559c1d2a7, 130 commits behind) fails `git apply --check`
  on `rust/tcl-vm/tests/safe_interp_e2e.rs`; target files changed by 11 commits since. Reimplemented on current rust
  instead, with the same owner (`Vm::resolve_interp_path`).

## Reproduction (fresh tclvm at rust d7c1f7b7, worktree /home/user/wt-2273)

Harness: run script under `tclsh8.4/8.5/8.6/9.0/9.1` (8.4.20, 8.5.19, 8.6.18, 9.0.5, 9.1.0 from
`make ensure-tcl-deps`) and `target/debug/tclvm --tcl-version X`, diff stdout, stderr and exit status.

- `repro.tcl` (the exact issue script): C prints `1 0 1` on all five; VM printed `0 1 could not find interpreter "a b"`.
- `controls.tcl`: before — `controls-before.txt`; after — `controls-after.txt`.

## Regression first

`cargo test -p tcl-vm --test safe_interp_e2e interp_path_subcommands` failed before the fix (`red.log`: `V8_4: 0 0 0`,
uncaught `interp issafe {a b}`) and passes after (`green.log`). Expectations are the identical output of all five
pinned releases for `regression.tcl`; `children` is checked on 8.6, 9.0 and 9.1 only.

## Fix

`interp exists`, `issafe`, `children`/`slaves`, `recursionlimit`, `hidden`, `hide`/`expose`, `invokehidden` and
`marktrusted` now resolve their path through `Vm::resolve_interp_path` instead of direct-child `child_id`.
`marktrusted` on a missing path now raises `could not find interpreter` (all five releases raise).

## After (fresh tclvm)

`repro.tcl` and `regression.tcl` MATCH on all five releases (`repro-after.txt`). The two remaining `controls.tcl`
differences are not path resolution:

- safe hidden-command set: VM hides only commands it implements (existing
  `the_unhidden_residue_is_genuinely_unimplemented` residue, same for a direct child);
- `interp children` accepted under 8.4/8.5 — new finding C121 (`c121-interp-option-gating.tcl`).

## Gates and PR (2026-12-08)

- `LANG=C.UTF-8 cargo test -p tcl-vm --no-fail-fast` (worktree needs `tmp/` linked for the 9.0.5 source tree and a
  UTF-8 locale for the tclsh-piped parity tests; without either, 6 unrelated tests fail on environment): 69 binaries,
  1748 passed, 0 failed. On the tree rebased to f4335bdd2: 1749 passed, 0 failed.
- `make rust-check`: exit 0 (first run only needed `cargo fmt`; command-backing --check OK, 393 commands).
- `make prep-pr`: exit 0, no formatting changes.
- WASM parity: runtime/rust already path-resolves the success rows; its divergences are C123 (`wasm-runtime-parity.txt`).
- Commit aaf44e46e (base d7c1f7b7), branch `claude/interp-nested-paths-2273`, PR #2784. A rebase + force-with-lease
  was refused by the session's permission policy, so the PR head stays on d7c1f7b7 (merges cleanly with f4335bdd2).

## Review follow-up: marktrusted must not expose hidden commands (Codex P2 on #2784)

Codex flagged that `interp marktrusted {}` now reaches the shared trust-clearing
helper, which exposed every hidden command. Checked against the pinned oracles:
C Tcl never exposes hidden commands on marktrusted — not for `{}`, an ordinary
child or a safe child (`file` stays hidden). The VM exposed them for every
path (the child forms were already wrong before this PR). runtime/rust's
`Interp::mark_trusted` only clears the flag, so the VM now matches it.

- Script: `marktrusted.tcl`; C output (8.4.20, 8.5.19, 8.6.18, 9.0.5, 9.1.0
  identical): `marktrusted-c.txt` → `{} 0` / `{} 0` / `0 1 {}`.
- Red (tclvm built at aaf44e46e): `marktrusted-red.txt` → `concat -1` /
  `list -1` / `0 0 file`.
- Fix: `Vm::mark_interp_trusted` clears `is_safe` (with the epoch bump) and no
  longer exposes. Regression `marktrusted_keeps_hidden_commands_hidden`
  (safe_interp_e2e, all five releases) red → green.
