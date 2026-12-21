# C240 TclOO receiver diagnostics

The chunk 06 baseline is `294af8a9d6db35e4033171b8db935f4b7c9775ea`.
A fresh `tcl diag` reports W123 at line 7, column 5 (1-based) on
the [original fixture](../repros/path-only-tcloo-receiver.tcl) with
Tcl 8.6, 9.0 and 9.1 profiles. Settled LSP diagnostics also report
it at line 6, column 4 (0-based). The qualified control stays clear.
Hover at 6:9 and 7:17 resolves `::K::alpha`, and completions at both
suggest `alpha`. See [product output](baseline-294af8a9d.json).

The native replay checked all 35 rows with checked-in toolchain pins
8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0, installed using `make
ensure-tcl-deps`. On the three TclOO releases, both original calls
return `hit`. Clearing the path, calling before creation, using the
name after a move, and relying on an uncalled factory all produce
`invalid command name "obj"`. Calling the moved or recreated
receiver returns `hit`. Tcl 8.4 and 8.5 reject `oo::class`.
See [native output](pinned-native.json).

## Candidate lifetime controls

The fail-first CLI tests on `26156cde2` observe the extra W123 before
the path is cleared and after both valid object creations. On the first
candidate, the original and the move/recreation control pass. Additional
fail-first tests on `24f1b44cf` show that the creation fact needs to
distinguish caught constructor failure and class destruction, and that
a moved local procedure has vacated the slot before namespace-path
dispatch. The receiver proof also still needs to see namespace deletion
(Q06.1 on the coordination board). The supporting Tcl pins matched
12 of 12 [additional native outcomes](review-native.json) from the
[traced scripts](repros/).

## Candidate command and namespace coverage

Exact `5c5bd4085` passes all eight focused CLI regressions. The
[fresh CLI replay](candidate-cli-5c5bd4085.json) matched 45 of 45
fixture/profile comparisons. Tcl 8.4 and 8.5 still report W002 on the
unavailable TclOO definer. On the 8.5 profile, the later W123 is now
absent with the definer error still emitted. The pinned Tcl 8.6.18,
9.0.5 and 9.1.0 [alias and moved class checks](alias-moved-native.json)
agreed on all six original Tcl outcomes.

The [product replay driver](replay/run-products.py) takes the product
worktree, the directory of installed Tcl pins and a JSON receipt path.
Build `tcl` and `tcl-lsp-server` first. The driver requires fresh binaries
for the CLI and LSP and checks the published diagnostics, hover and
completion controls.

## Separate follow-up for method-triggered destruction

After an explicit inherited TclOO `destroy` call, the
[fixture](repros/method-destruction.tcl) raises
`invalid command name "obj"` on Tcl 8.6.18, 9.0.5 and 9.1.0. The fresh
candidate [probe](method-destruction-5c5bd4085.json) shows no W123 at
that later call. The registry does not currently supply an object
lifetime transition for the inherited method. A follow-up should resolve
the dispatch and its actual method provider before consuming a
registry-declared lifetime effect. Overridden methods and a different
live instance of the same class are needed as controls. The operator
recorded this as a separate follow-up under whiteboard Q06.2.

Fresh `5c5bd4085` also matched 39 [LSP checks](candidate-lsp-5c5bd4085.json)
across Tcl 8.6, 9.0 and 9.1. All 27 settled diagnostics checks passed.
At both receivers in the original fixture, hover and completion still
returned `::K::alpha` across the three profiles (12 checks).

Exact `f1cada810` adds relative namespace deletion through an alias and
retirement of a moved class after its old name was reused. The candidate
passed nine focused tests, [50 fresh CLI rows and 42 LSP checks](candidate-f1cada810.json),
and [six additional pinned native comparisons](relative-alias-reused-native.json).
The method-triggered destruction follow-up is [#3224](https://github.com/bitwisecook/tcl-lsp/issues/3224).

The Tcl 9.1 Tk attribute-table analogue remains clear of W123 at both
calls in fresh CLI and settled LSP. See the [fixture](repros/tk-control.tcl)
and [receipt](tk-control-f1cada810.json). The unmarked issue scopes and
their archived controls are indexed in the [handoff](HANDOFF.md).

## Tcl release difference during active teardown

The [active frame fixture](replay/delayed-teardown/delayed-teardown.tcl)
observes a path pointing to a namespace whose evaluation frame is still
active when deletion is requested. Tcl 8.6.18 rejects that path call
immediately. Tcl 9.0.5 and 9.1.0 print `hit` while the frame is active
and reject the call after it unwinds. The [pinned native output](chunk06-native-delayed.json)
records the start and end of dispatch on the three releases.
`463047ac9` passes the ten focused CLI tests, including precise W123
lines for this case on all three supported releases. The
[teardown replay driver](replay/run-teardown-control.py) checks this
release-specific control through fresh CLI and LSP binaries.

Fresh `463047ac9` matched all 50 CLI and 42 LSP checks, plus
the release-specific active-frame check in the CLI and settled LSP on
Tcl 8.6, 9.0 and 9.1. The native oracle matched the expected result on each
release. [Product matrix](candidate-463047ac9.json) [Active-frame replay](active-frame-463047ac9.json)

The pushed candidate `c6a75431c` merges `rust` `6c75172b9`, which
contains C231's registry arithmetic change. Its pending gates are rerun
against that registry input.

Fresh binaries at synced `c6a75431c` pass the same 50 CLI rows,
42 settled diagnostics and editor checks, and all three supported Tcl
active-frame comparisons. [Synced product matrix](candidate-c6a75431c.json)
[Synced active-frame replay](active-frame-c6a75431c.json)

Both local gates passed at `c6a75431c`, including all 30 prep-pr smoke
checks and the 393 core command backing check. The compiler library suite
passed 7,251 tests with two ignored. The Tcl 9.1 Tk control stayed clear
of W123 in both fresh products. [Tk replay](tk-control-c6a75431c.json)
[PR #3225](https://github.com/bitwisecook/tcl-lsp/pull/3225)
[Exact-head CI](https://github.com/bitwisecook/tcl-lsp/actions/runs/50683985884)

## Class command replacement from PR review

Exact `c6a75431c` misses both W123 rows when a procedure takes over the
original or relocated class command. Pinned Tcl 8.6.18, 9.0.5 and 9.1.0
reject both calls after the replacement. They dispatch the controls before
replacement and keep the relocated class live after a procedure reuses its
old spelling. [Fail-first CLI and native receipt](class-replacement-red-c6a75431c.json)
[Review finding](https://github.com/bitwisecook/tcl-lsp/pull/3225#discussion_r4995172073)

The review checkpoint `e2502f523` records established procedure and alias
replacements for the receiver lifetime proof and checks each class move's
captured slot. The expanded fixture covers an uncalled and skipped proc
replacement, invalid formals, an error during argument substitution, and
replacing the moved class before moving the new procedure again. It also
covers replacing a class with an alias. [Fixture](replay/class-replacement/class-replacement.tcl)
[Fresh replay driver](replay/run-replacement-control.py)

Independent review found that an empty expanded operand can make a protected
procedure or alias declaration fail while the class remains callable. Each of
the three supported Tcl pins retains the class in both added controls. The
review also found that walk-local offsets needed to follow the document through
analyser reuse and snapshot restoration. `86433e99d` declines replacement
proof for expanded or computed operands, stores proven replacements on the
analysis result, and checks current execution context before adding a fact.
The analyser regression reuses the same source offset for an executed
replacement in one document and a skipped declaration in the next.

`2918bfc8f` also carries the expansion and execution facts into the proc
handler for nested substitutions. All three native Tcl pins preserve the
receiver after an invalid expanded nested declaration and a declaration
skipped by expression short-circuit evaluation. The expanded fixture
needs W123 at lines 21, 26 and 29 after the successful replacements.

Fresh `e9337786a` passes all eleven focused CLI tests and the analyser
reuse and snapshot regression. Its fresh product matrix passes 50 CLI
rows, 42 editor checks, and all three supported Tcl profiles for both
active-frame teardown and class replacement. `0927b696b` refreshes a
single generated ledger line number and leaves product sources identical.
[Product matrix](candidate-e9337786a.json) [Active-frame replay](active-frame-e9337786a.json)
[Class replacement replay](class-replacement-e9337786a.json)

Published `ff5c8e065` passes `make rust-check`, `make prep-pr`, all
30 smoke checks, 11 focused tests and the snapshot and reuse regression.
Fresh CLI and LSP match all 50 diagnostic rows and 42 editor checks,
the three active-frame comparisons, the three class-replacement
comparisons, and both Tk controls. The 7,252 compiler library tests
passed on `e9337786a`, with two existing ignores. The closing commits
regenerate the ledger and extract the proc checks into private helpers.
[Exact workflow](https://github.com/bitwisecook/tcl-lsp/actions/runs/50689430115)
[Fresh product matrix](candidate-ff5c8e065.json) [Active-frame replay](active-frame-ff5c8e065.json)
[Class replacement](class-replacement-ff5c8e065.json) [Tk control](tk-control-ff5c8e065.json)

Exact review also reproduced the separately tracked inherited `destroy`
behavior on the instance command and on the class command. Fresh
`ff5c8e065` omits W123 after both dispatches, while Tcl 8.6.18, 9.0.5
and 9.1.0 report `invalid command name "obj"`. Class-object destruction
adds a control to the existing #3224 method-lifetime follow-up under
Q06.2. [Both exact probes](method-destruction-ff5c8e065.json)
[Class-object fixture](repros/class-method-destruction.tcl)
[Review finding](https://github.com/bitwisecook/tcl-lsp/pull/3225#discussion_r4995377400)


## Clean merged verification

C240 is verified complete on merged `rust` `8b5d92673c073bad4fc6ead95230e2b6c70befc9` from PR #3225.
A clean worktree built fresh CLI and LSP binaries. The replay passed all
50 CLI rows and 42 settled diagnostics, hover and completion checks. All
three pinned Tcl profiles agreed on both the active-frame teardown split
and the class-replacement controls. Both Tk controls stayed clear of W123.
Inherited `destroy` remains covered by the separate #3224 follow-up.
[Fresh product matrix](merged-product-8b5d92673.json)
[Active-frame teardown](merged-active-frame-8b5d92673.json)
[Class replacement](merged-class-replacement-8b5d92673.json)
[Tk control](merged-tk-8b5d92673.json)
[Method follow-up](merged-method-destruction-8b5d92673.json)
[GitHub issue evidence](https://github.com/bitwisecook/tcl-lsp/issues/2994#issuecomment-7896324185)

## Supplemental touched-crate suites

The compiler and CLI unit, integration and doc targets at exact
`ff5c8e065` pass 11,385 tests with six ignored. The initial local WASM
run could not create the cache in the read-only home directory. Rerunning
`wasm_codegen` and `wasm_execute` with the pinned Wasmtime executable and
a workspace `XDG_CACHE_HOME` passed all 50 tests across the two targets.
[Per-target results and cache failure details](touched-suites-ff5c8e065.txt)
