# #3271 (PR #3419), paused 2026-12-24T10:18Z

- PR head `a377c93fd`: CI green, every local gate passed on it. Not merged: Codex found a false T100 it adds.
- `claude/2.2.8-01-3271-wip` (`bd1330f2a` is the measured build; the commit after it leaves braced words out and was never compiled): PR head + `rust` `b1337f041` + 02's `etherparse` commit + the unfinished T100 fix.
- On `ae2344a18` (that merge without the fix): `rust-check`, `prep-pr`, all replays pass. Suites were stopped.

## The T100 fix

`BodyWrites::taints` (`taint.rs`) joined into each written name the taint of every name the command reads.
Now each command of a nested body is evaluated in order with the taints known inside the body, again only
when the statement holds a loop, and a value a later command of the same script replaces is dropped when the
statement holds no loop and no `catch`.

`taint_compare.py` runs 1,080 pairs, a nested body and the same script as a statement. Pairs with a warning
only the nested form has: `rust` 0, PR 500, WIP 28.

Of the 28 left:

- `set b {$a}` after `gets stdin a`: `BodyWriter.args` keeps the text only, so `call_result_taint` reads `$a`
  in a braced word. Leave out braced words (`CommandWord::braced_literal`) when computing the stored taint.
- `foreach … {set b $a; set b [string length $a]}`: the last write wins in a loop as well unless `break`,
  `continue` or an error leaves the body between them.

Not run on the WIP head: unit tests, the timing of a large body, corpus against a `rust` `b1337f041` build
(the last corpus run used an older base, so its 38 differences are mostly those of #3392 and #3410), gates.

Files: `batch.py` (programs before and after `tcl opt` against tclsh), `corpus.py`, `gen*.py`,
`programs.tar.xz` (`n71` 2,432 and `a71` 162 programs), `g71.sh` (gates), `pr71d.md` (PR body in use).

The maintainer's answer (2026-12-24): #3419 may merge with the `foreach` case left, if the corpus shows no such
case, with an issue filed for it. That is for when work resumes.
