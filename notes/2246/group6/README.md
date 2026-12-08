# #2246 — group 6

Baseline: rust 79857da2 (fresh debug `tcl`, `tcl-lsp-server`). Fixed: branch `claude/group6-2246`.

Oracles (`cases/oracle.txt`): pinned 8.5.19, 8.6.18, 9.0.5, 9.1.0 raise `can't read` for cases 0–3 and run
4–5; 8.4.20 has no `dict`.

Cause. `dictionary_value_at_body` (analyser W210 `dict with`/`dict update` harvest) answers from the SCCP value
of the version the body statement reads, then from that version's same-block definition, then from a
name-level fallback that walks back to the last literal `set d` and skips any non-barrier statement, so it reads
through `dict unset`/`dict set`. The SCCP value is unavailable because `widen_at_barrier` widens *every*
version, including the earlier versions of the name the barrier itself defines (`d#1 = a 1`, `d#2 = ""` become
overdefined). The fallback was needed because `::tcl::dict::with` used to omit the SSA use; #2790 (3aa8dda2d)
fixed that.

Baseline (`base-cli.txt`, `base-shapes/`): the defect cuts both ways.

| shape | Tcl | base W210 |
|---|---|---|
| `dict unset d a; dict with d {…$a}` (exact report, top level and proc) | error | missing |
| `dict unset d a; dict update d a v {…$v}` | error | missing |
| `dict set d b 2; dict with d {…$b}` | ok | false |
| `set d {}; dict set d a 1; dict update d a v {…$v}` | ok | false |
| `dict set d b 2; ::tcl::dict::update d b v {…}` | ok | false |

Fix. SCCP keeps the earlier versions of a name a barrier defines itself (every later read sees its new
version), so the lattice holds the dictionary as it reaches `dict with`; the harvest answers from the lattice,
or the version-exact same-block definition, or nothing. Name-level fallback removed.

Red: `red-summary.txt` (CLI `[]` vs `[3]`, LSP `{}` vs `{2}`). Green: `green-cli.txt` (24 files x 2 dialects
all agree with tclsh), `green-lsp.txt` (settled LSP).

## PR

https://github.com/bitwisecook/tcl-lsp/pull/2807 — one commit, head 402da3a9, base rust 0f9271d8. Gates in
`gates.txt`: tcl-compiler 69 binaries 10523 passed 0 failed 6 ignored (base 79857da2: 10522); tcl-cli 19 / 349 / 0;
tcl-lsp-server 7 / 2475 / 0 / 6 ignored; `make rust-check` (after `cargo fmt --all`) and `make prep-pr` exit 0.
rust advanced to ad097fb3 (#2484, number parsing in tcl-vm/runtime only) before the push: no overlap.
