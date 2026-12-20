# Chunk 01 closeout checklist

Q01.20 keeps C221 as the last marked release item and keeps the inherited
post-RC queue separate. This checklist is pending the C221 merge replay and
the steward's independent completion review.

## Merged and replayed

All ten merge commits were checked as ancestors of `rust` at `fdeecbe76`.
The issue receipts record the original clean-build replays.

| Issue and finding | PR | Merge | Replay |
| --- | --- | --- | --- |
| #2065, C243–C244 | #3048 | `2ae59130` | [55 product rows on 8fd3a919](https://github.com/bitwisecook/tcl-lsp/issues/2065#issuecomment-7783789174) |
| #973, C245 | #3056 | `eb43eccf` | [60 product pairs and 72 native/product receipt rows](https://github.com/bitwisecook/tcl-lsp/issues/973#issuecomment-7812336509) |
| #1956 | #3078 | `c3039519` | [46 product rows and Tcllib Practcl navigation on eb43eccf](https://github.com/bitwisecook/tcl-lsp/issues/1956#issuecomment-7813237307) |
| #3070, C250–C252 | #3081 | `67b9a2b7` | [Regression, review and #2065 control replays](https://github.com/bitwisecook/tcl-lsp/issues/3070#issuecomment-7813237719) |
| #2914 | #3088 | `ec039233` | [45 CLI and settled-LSP pairs](https://github.com/bitwisecook/tcl-lsp/issues/2914#issuecomment-7806439733) |
| #3110, C287 | #3120 | `45001a83` | [24 review fixtures, dialect case, and CLI/editor regression](https://github.com/bitwisecook/tcl-lsp/issues/3110#issuecomment-7853163076) |
| #3109, C286 | #3128 | `cbc8620c` | [Qualified import definition and references, with 18 e2e tests](https://github.com/bitwisecook/tcl-lsp/issues/3109#issuecomment-7855369866) |
| #3175, C338 | #3189 | `7007366c` | [Tcllib class-member W120 and unqualified Tk controls on 1523225e](https://github.com/bitwisecook/tcl-lsp/issues/3175#issuecomment-7867129993) |
| #1655, C246 | #3107 | `1523225e` | [18 Clay prefix tests and 40 replay entries](https://github.com/bitwisecook/tcl-lsp/issues/1655#issuecomment-7867130134) |
| #3199, C352 | #3201 | `fdeecbe7` | [Three regressions and 50 native/product comparisons](https://github.com/bitwisecook/tcl-lsp/issues/3199#issuecomment-7867425327) |

The #973 residuals have issue checkpoints [#3097](https://github.com/bitwisecook/tcl-lsp/issues/3097)
and [#3100](https://github.com/bitwisecook/tcl-lsp/issues/3100). The #3070
TclOO instance-command residual is filed as [#3101](https://github.com/bitwisecook/tcl-lsp/issues/3101).
Chunk 17 owns and completed the separate [#3174 / C337 follow-up](https://github.com/bitwisecook/tcl-lsp/issues/3174#issuecomment-7842741591).
The #2914 exposed W210 case became [#3098 / C279](https://github.com/bitwisecook/tcl-lsp/issues/3098)
under chunk 02.

## Release item remaining

[#2953 / C221](https://github.com/bitwisecook/tcl-lsp/issues/2953) is shared
with chunk 03. Chunk 01 published the positioned binding proof and W220 fix
at `c465226ca` on `codex/2.2.8-01-2953`. Its fresh W220 replay passes all
30 product probes. All 15 native rewrite comparisons match, with the
earlier store preserved after an unread source and removed in the
no-source control. Chunk 03 owns the combined PR, gates and merged replay.
The maintainer directed leaving it open until a runtime-stable workspace
source proof exists. The exact relative-path repro remains conservative
because Tcl's runtime working directory selects the file. The workspace
candidate covers a literal absolute source at a project entry and checks
the command effects of the entry and the sourced library. The ordinary,
immediate rebind, delayed rebind, inherited trace and relative-cwd controls
agree with all five pinned Tcl interpreters. The four focused tests and all 40 fresh workspace diagnostics pass at
`326248d21`. Combined [PR #3217](https://github.com/bitwisecook/tcl-lsp/pull/3217) at
`f9d9813e2` passes both local gates and 150 pinned Tcl rewrite comparisons.
The deferred-procedure, substituted-source, and direct-source controls
passed on the original integration proof. The exact settled editor replay
at `15aaff049` and the exact CLI replay at `78c3e0c04` showed that an
alias to `source` or `eval $script` could still report W220 on the first
observable store on all five dialects. The PR remains held.

The shared correction on `codex/2.2.8-01-2953-entry` at `25a0af5af`
requires a closed workspace entry and one exact admitted dependency. The
compiler continues to check both files' executable effects. An additional
admitted file invalidates the editor proof, even if the index finds no
literal incoming source edge. The exact checkpoint also restores the
watched-delete lock order and passes seven watcher tests, 45 native rows
and 90 fresh diagnostic rows. It is a fast-forward from the published PR
head. Chunk 03 retains the combined PR, exact gates, merge and clean
replay. The checkpoint is held pending publication and the exact checks.
[Independent exact editor results](c221/repros/inherited-substitution/exact-15aaff049/)
[Corrected checkpoint receipt](c221/final-entry-25a0af5af/)
[Candidate receipt](c221/chunk-01-w220.md)

## Deferred and post-RC checkpoints

The maintainer's [#2143 deferral](https://github.com/bitwisecook/tcl-lsp/issues/2143#issuecomment-7885797948)
continues to apply. This item remains open for per-declaration provenance
and lifetime records. The source checkpoint is the [archived draft and
owner notes](../2143/group8/), with the release replay at
[2143/README.md](2143/README.md).

The steward confirmed post-RC chunk 01 as the successor for the unmarked rows under Q01.21.
A branch is listed where a candidate exists. The issue and audit references
are the checkpoints for work without a candidate.

| Issue and finding | Checkpoint |
| --- | --- |
| #3202 §1 and F3 | [PR #3205](https://github.com/bitwisecook/tcl-lsp/pull/3205) still publishes `95c21bac8`. The TclOO review correction at `d46f2db62` passed both local gates, all 553 analyser tests and [15 pinned native and fresh editor rows](../3202/chunk01/definition-suffix-d46f2db62.tsv). Mainline `db753102c` is included in `5dd05f812` on `codex/2.2.8-01-3202-checkpoint`. Run both gates at the resync and refresh exact review and CI before merging the post-RC PR. [Round-nine review](https://github.com/bitwisecook/tcl-lsp/pull/3205#discussion_r4993233338) |
| #3202 namespace existence and F4 | `f561cd89c` on `codex/2.2.8-01-3202-namespaces` has the namespace regression. Reuse the command-binding lattice's namespace transfer and intersection rules at actual prefix-body entry. F4 is the unset-variable read through a bound script. [Validator report](validation/chunk-01-1655/REPORT.md) |
| #3204, C353 | Start from `fdeecbe76` with the native stock-command sweep. Preserve package/auto-load controls, runtime retirement, and namespace deletion and recreation. [Validator report](validation/chunk-01-3199/REPORT.md) |
| #3108 | Load-level and factory-body command-substitution completion. [Issue repros](https://github.com/bitwisecook/tcl-lsp/issues/3108) |
| #3111 | Retired-command class and alias hover, lookup path and cross-document navigation. [Issue repros](https://github.com/bitwisecook/tcl-lsp/issues/3111) |
| #3114–#3117, C289–C292 | Reproduced on the #3081 validation. Scope is the positioned namespace/command binding and editor consumer, with the issue variants retained as controls. [Validator report](validation/chunk-01-3070/REPORT.md) |
| #3176–#3178, C339–C341 | Reproduced on the #3078 validation. Preserve the Clay/Tool navigation gains while checking replaced definers, W210 and W120; coordinate diagnostic effects with the corresponding owners. [Validator report](validation/chunk-01-1956/REPORT.md) |
| #3196 | Historical aliases and qualified import references remain after the scoped #3128 fix. [Issue repros and exact threads](https://github.com/bitwisecook/tcl-lsp/issues/3196) |
