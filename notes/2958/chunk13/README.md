# #2958 catch, list and expression baseline

The fresh product baseline is `3cc1251deedde14edd4d6719ba40f47940fcc28e`.
The archived `notes/2207/group8/draft.diff` predates the merged catch slot
and condition work. It does not apply to current rust.

The five pinned Tcl builds and TclVM agree on the ordinary result and
error controls. The native listing uses a local store in the catch body,
`list` for the statement and value cases, and `exprStk` for the unbraced
expression word. Tcl 8.4 uses stack `listindex`. Later releases use
`listIndexImm` for the small literal index. Tcl 8.4 invokes `info exists`
normally inside `list`. Tcl 8.5–9.1 compile it to `existScalar` and name the
local. The codegen baseline begins the catch correctly and still invokes
its typed `set` body generically. Statement list, statement index and the
nested unbraced expression also take generic paths. The Tcl CLI layout
test first fails on the 8.4 catch body at `8ea18c312`.

A read trace rebinds `expr` after it was entered. Pinned Tcl uses the initial
binding once. Baseline TclVM 8.5–9.1 switches to the replacement on the
first call. Tcl 8.4 keeps the initial binding on both calls. [Native layouts](normalized.txt)
[Runtime witnesses](replay.txt) · [Product red test](product-red.log)

Candidate `247489ebb` passed 15 CLI tests and both compiler corpora. The
catch bodies store their existing local slots directly. Both statement and
value `list` forms preserve the inner `info exists` decision, and the index
form uses the release's stack or immediate instruction. Unbraced one-word
expression substitutions use `exprStk` and the read-trace rebind control
now agrees. A fresh TclVM matched all ten pinned runtime runs for stdout,
stderr and exit status. `tcl_probe.py diag --require-fresh --show-suppressed`
succeeded for all five dialected CLI checks. [Product candidate](product-candidate.txt)

Independent review found four regressions in the first candidate. The
catch body can see `set` rebound before its typed local store. A composite
list argument can yield across its command substitution. Tcl 8.5 looks
up a non-procedure `list` after its arguments have run. Dynamic and nested
index failures carry `TCL VALUE INDEX`. The preceding candidate returned
`0 ORIGINAL`, rejected the coroutine with `cannot yield: C stack busy`,
returned `X` for an 8.5 command whose new implementation returns `NEW`,
and lost the index error code. It also chose an immediate for `end` and
`-1` in Tcl 8.5. [Pinned runtime differences](review-replay-red.log)

## Revised candidate

Candidate `efc636a871d1efc0bd346e74a7ff97fdfb49d65f` guards the typed catch
store with the existing command-entry replay, preserves suspendable list
word concatenation, follows the release's list entry and index encoding
rules, and maps the typed list index error into TclVM's completion.

All 149 focused tests passed, including the 15 CLI compile verbs, both
compiler corpora, 102 TclVM script tests and 30 TclVM CLI tests. The fresh
CLI diagnostic probe passed on all five release profiles. Fresh TclVM
matched Tcl 8.4.20–9.1.0 in all 27 applicable runs, comparing stdout,
stderr, exit status, and the reported result and error code. This includes
the catch rebinding, list rebinding and suspension controls, and dynamic
and nested index failures. The full local gates and merged replay remain.

[Focused tests](2958-revised-candidate-tests.log) ·
[Pinned replay](2958-revised-candidate-replay.txt) ·
[Fresh CLI probe](2958-revised-candidate-fresh-probe.json)

Repeat the TclVM comparison with `python3 replay-2958.py /path/to/tclvm
--reference /path/to/reference-bin`. The reference directory contains the
five manifest-pinned `tclsh<major.minor>` binaries.

`make rust-check` passed at `efc636a871d1efc0bd346e74a7ff97fdfb49d65f`.

After merging `rust` `8fd3a9191`, the refreshed `make rust-check` also
passed at pushed head `d563839bca70b4026f49745e39e8c13fe543b031`.
`make prep-pr` is running at handoff.

## 20:05Z check-in handoff

Both refreshed gates passed on `d563839bca70b4026f49745e39e8c13fe543b031`. That `prep-pr` run completed at 19:29Z with 30 passing smoke tests. Current `rust` `c9321c731` changes shared `exec.rs`, and the merge preview is clean. Merge current `rust`, refresh both gates on the incoming paths and open a PR with `Refs #2958`.

[Gate logs and additional receipts](handoff-evidence/)

## 20 December resync

[PR #3212](https://github.com/bitwisecook/tcl-lsp/pull/3212) is at `8efeaf9b` with `rust` `fdeecbe762` merged. Both local gates passed, including 30 smoke tests. Fresh TclVM matched all 27 pinned comparisons on Tcl 8.4.20–9.1.0, and the CLI probe had no freshness warnings on the five profiles. [Exact gate and replay receipts](resume-8efeaf9b/)

## Exact-head CI follow-up

The `8efeaf9b` CI run caught four compiler failures. Statement-position
list preserved the two original substituting push lines. The
value-position path had lost its explicit `EVAL_STK` and generic word
emission also lost a nested string-length specialisation. The catch and
lindex assertions still expected generic invokes. Pinned Tcl 8.6 and
9.1 share a marker between the adjacent catch `set` and its whole-word
substitution before storing the local slot.

Candidate `7413f3cf` passes each source word and its line to the original
value-position emitter and keeps the ordinary statement word path.
The catch emitter shares the adjacent marker and the test checks the
actual local store, replay text and command count. The lindex test now
checks a literal immediate operand. Both focused unit regressions and
all 223 codegen, depth and golden tests passed locally.
[Failing Rust shard 1](https://github.com/bitwisecook/tcl-lsp/actions/runs/50618774325/job/156191541398) ·
[Shard 2](https://github.com/bitwisecook/tcl-lsp/actions/runs/50618774325/job/156191541401) ·
[Shard 4](https://github.com/bitwisecook/tcl-lsp/actions/runs/50618774325/job/156191541337) ·
[Regression results](resume-7413f3cf/)

Independent review of `7413f3cf` identified an enclosing-command replay
marker attached to a bracketed list argument. The fail-first
`ac52b2c58` regression runs a read trace in the first argument that
rebinds the command in the second. All five pinned shells print
`1 rebound` and `reads=1`. The fail-first TclVM prints
`1 {1 rebound}` and `reads=2` on Tcl 8.5 mode. The correction at
`3411c066b` assigns the replay to the bracketed command and retains
the first argument's value.
[Native and fail-first evidence](nested-list-replay/)

Both gates passed on `3411c066b`, including 30 smoke tests.
The full compiler unit suite passed 7,248 tests with two existing ignores.
All 223 codegen, depth and golden tests, the CLI specialisation test and
all 33 TclVM CLI integration tests passed. The fresh TclVM matched the
27 original and 10 new pinned comparisons, including the rebound list
argument and the multi-command coroutine control. All five diagnostic
probes were fresh. [Gates and replay](resume-3411c066/)

The branch merged disjoint `rust` `602becf29` under Q05.5 and
[PR #3212](https://github.com/bitwisecook/tcl-lsp/pull/3212) fast-forwarded
to `796d83377169b6bbee54152abe061eeb7c663a5d`. The product diff is
byte-identical across the merge. Exact-head CI and code review apply to
the published head. The clean merged replay awaits the release order.

The published head's review identified a second replay case in
statement-position lindex. The fail-first `aec81a577` reproduces a
read trace rebinding the second operand's command. All five Tcl
references return `first` with `reads=1`. The published product emits a
bad index error in Tcl 8.5–9.1 profiles by replaying the enclosing lindex.
Candidate `72f44fe99` uses the ordinary statement word emitter with the
argument's source snapshot while retaining the list index opcode.
[Review](https://github.com/bitwisecook/tcl-lsp/pull/3212#discussion_r4993053449) ·
[Pinned fail-first evidence](statement-lindex-replay/)

## Statement argument follow-up

Independent review reproduced three coroutine failures on the initial
statement-word correction. Tcl 8.6–9.1 suspend inside composite and
multi-command lindex arguments and inside multi-command list arguments.
`9ea1e9762` pins those cases alongside the passing composite list control.
Restoring explicit-stack word evaluation exposed missing nested replay
boundaries for bare, quoted and composite expressions and compiled eval.
`4bc2dcc47` pins each form and the quoted llength case.

Candidate `140343788` uses the existing explicit-stack argument emitter
in both statement consumers and applies the #3064 nested marker policy.
The lexical word owner supplies the same source span for a bare or
quoted whole-word substitution. It shares its common match with
nested token recovery. All five focused TclVM tests and 72 pinned
comparisons passed, with all earlier arguments evaluated once.
[Coroutine fail-first](list-statement-suspension/) ·
[Word-form fail-first](list-replay-word-forms/) ·
[Candidate replay](resume-14034378/)

## Composite bracket parsing

[The re-review](https://github.com/bitwisecook/tcl-lsp/pull/3212#discussion_r4993241378)
found that the flattened template scanner could end a nested script
at a literal `]` inside braces or quotes. Fail-first `da0e849f3` adds
the braced, quoted, escaped and commented forms in statement and value
positions. The pinned Tcl references keep the literal bracket and
the nested assignment side effect.

Candidate `ab898a89a` uses the existing Tcl lexer substitution extent
in template and command word emission. The former counter no longer
decides which bracket closes a script. All six focused TclVM tests and
77 pinned comparisons passed.
[Native and fail-first evidence](list-composite-brackets/) ·
[Candidate replay](resume-ab898a89/)

[PR #3212](https://github.com/bitwisecook/tcl-lsp/pull/3212) was fast-forwarded
to `ab898a89a0c4c73f9fb5633e2b703a284cfd1469` with `602becf29` merged.
Both exact local gates passed, including all 30 smoke tests. The full
compiler unit suite passed 7,248 cases and the three codegen integration
suites passed 223. The CLI specialisation check and all 37 TclVM CLI tests
passed. Fresh binaries matched the 27 original and 50 extended pinned
comparisons, and all five diagnostic freshness probes passed.
[Exact-head receipts](resume-ab898a89/)

Both review threads are resolved and the
[exact-head code review](https://github.com/bitwisecook/tcl-lsp/pull/3212#issuecomment-7885775400)
is clean. All eight [exact-head CI checks](https://github.com/bitwisecook/tcl-lsp/actions/runs/50635568279) passed. The merge and clean merged replay await the release order.

## Full pinned replay

Add `--extended` to the replay command above to run all 77 comparisons,
including the 50 nested rebinding, suspension and bracket-boundary controls.
The runner compares stdout, stderr and exit status for each case.
