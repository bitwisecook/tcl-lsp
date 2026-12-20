# Narrowed #3205 candidate

PR #3205 head `17c402477` contains `rust` `fdeecbe76`. The two round-six
regressions failed on checkpoint `ccb2092a0`. The 19 focused Clay prefix
tests, all 553 analyser tests, `make rust-check`, and `make prep-pr`
passed. Prep-pr ran 30 smoke tests.

The [fresh candidate replay](candidate-17c402477.tsv) used
`tcl_probe.py lsp symbols --require-fresh` and the manifest-pinned
Tcl 8.6.18, 9.0.5 and 9.1.0. The decisive output is the manufactured
`W` class symbol. A direct definition after a possible loop definition
restores the symbol on all three releases. When a namespace path
selects a helper that errors before the global helper, Tcl stops and
the symbol stays absent on all three releases. A local helper installed
inside a namespace body that also modifies the path executes natively,
but the prefix walk abstains because that body does not establish a
proven command table. That case belongs with the existing post-RC
namespace remainder.

The direct redefinition and caught rename controls also ran on
Tcl 8.4.20 and 8.5.19. Native `namespace path` is available on 8.5
and later. The workspace/namespace-existence and the bound-script
unset-variable work remains on #3202, checkpoint `f561cd89c`
on `codex/2.2.8-01-3202-namespaces`.

[PR exact-head receipt](https://github.com/bitwisecook/tcl-lsp/pull/3205#issuecomment-7886736004)
[Issue handoff](https://github.com/bitwisecook/tcl-lsp/issues/3202#issuecomment-7886742140)

## Exact-head review follow-up

[Round seven](https://github.com/bitwisecook/tcl-lsp/pull/3205#discussion_r4992964848)
found that the prefix walk could stop at a possible error in an empty loop
inside a `catch` and skip a later definition. Tcl skips the loop, installs
the namespace-local helper, then errors when the next procedure calls it.
The overall native factory case errors on Tcl 8.6.18, 9.0.5 and 9.1.0.
The exact `17c402477` LSP binary nevertheless outlined the manufactured class.

The follow-up branch merges `rust` `602becf29`. The Rust test at
`c9a53c035` fails for the new row and keeps the normal-completion catch
control green. The native standalone witnesses also agree on all five pins.
They return `1 stop` for the unvisited suffix and `0 done` for a normal
caught body.

Checkpoint `b535df9ee` joins the visited effects and makes further
command-table lookups unproved if the caught walk could have stopped
before seeing all effects. All 19 focused Clay tests and the full
553-test analyser suite pass. The branch is
`codex/2.2.8-01-3202-checkpoint`. Normal exact gates still precede the next
push to the existing PR.

`b535df9ee` now passes `make rust-check` and `make prep-pr`, including
the 30 smoke tests. It is the exact [PR #3205 head](https://github.com/bitwisecook/tcl-lsp/pull/3205#issuecomment-7887328389).
The [fresh replay](caught-suffix-b535df9ee.tsv) matches the native class
presence for all six comparisons on pinned Tcl 8.6.18, 9.0.5 and 9.1.0.
The corrected replay and successful catch complete the candidate evidence.
Exact CI and review are pending. Q01.21 records the agreed post-RC successor.


## Runtime-selected body review

[Round eight](https://github.com/bitwisecook/tcl-lsp/pull/3205#discussion_r4993119470)
found a separate unchecked suffix in a runtime-selected `uplevel` body.
The exact `b535df9ee` editor outlines the class even though pinned
Tcl 8.6.18, 9.0.5 and 9.1.0 stop before reaching the factory.
The [prefix-only oracle](runtime-uplevel-oracle.tcl) reports `1 stop`
on all five pinned Tcl versions. The Rust row at `9e5966056` failed
at that case.

The first correction at `e82f733ed` dropped an existing successful
terminal call in the runtime-selected namespace control. Follow-up
`95c21bac8` distinguishes a possible unvisited suffix or nested script
from that terminal-call completion fallback. All 19 focused Clay
tests pass. The checkpoint is pushed to
`codex/2.2.8-01-3202-checkpoint`; the PR retains its last gated head
until the exact local gates are complete.

`95c21bac8` passed both exact local gates on `rust` `602becf29`
and all 553 analyser tests. The [fresh candidate replay](runtime-uplevel-95c21bac8.tsv) matches native Tcl for all six comparisons
on Tcl 8.6.18, 9.0.5 and 9.1.0, including the positive body control.
[PR #3205](https://github.com/bitwisecook/tcl-lsp/pull/3205#issuecomment-7887767594)
now publishes that checkpoint for exact CI and review.

## TclOO definition-body review

[Round nine](https://github.com/bitwisecook/tcl-lsp/pull/3205#discussion_r4993233338)
found a nonterminal `foreach` in an ordinary TclOO definition that leaves
a following procedure definition unread. The following call then uses an
incorrect global fallback and the editor outlines a phantom factory result.
Pinned Tcl 8.6.18, 9.0.5 and 9.1.0 stop before the factory. The regression
fails first at `cee553058`.

The conservative intermediate `25cd701c7` also suppressed a valid class
following `superclass oo::class; method sample {} {return sample}`.
The fresh symbol replay exposed this and `00e6fc534` pins it. Independent
`prefix_review` found the same loss with a stock forward, an export and
the prefix form of a wrapper. The combined positive fails first at
`6a71a53fc`.

Checkpoint `4048f0c6a` on `codex/2.2.8-01-3202-checkpoint` uses the
stock member grammar, including abbreviation and wrapper resolution, to
identify a wholly declarative suffix. The walk keeps a suffix opaque when
arbitrary statements may execute after a declaration that could error.
All 19 focused Clay tests and the full 553-test analyser suite passed.
The exact product gates and pinned editor replay follow before updating
the PR from `95c21bac8`. Q01.21 keeps this work in the post-RC successor
lane.

The generated registry ledger is current at `d46f2db62`. Both local
gates passed on that exact head. The [fresh symbol replay](definition-suffix-d46f2db62.tsv)
matches native Tcl on 15 rows. Three valid definitions retain the class,
including stock abbreviations, forwards, visibility and wrapped methods.
The incomplete definition and the unreachable suffix after a malformed
member leave the class absent. The staging branch merges `rust`
`db753102c` cleanly at `5dd05f812`. Both exact local gates passed again,
as did the [15 current-base symbol comparisons](definition-suffix-5dd05f812.tsv).
PR #3205 publishes `5dd05f812`. The exact review is clean, with no unresolved
threads. [Exact CI](https://github.com/bitwisecook/tcl-lsp/actions/runs/50645904042)
reports 32 passed and 16 skipped, including all eight required checks.
The Q01.21 post-RC hold remains in effect.
