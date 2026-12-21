# Chunk 11 VM rows

The fresh TclVM baseline on `fdeecbe762a4981629f829de5ce46744e757602c` was compared with the five pinned Tcl shells. C172 already matches. The VM refuses the compiled `array for` on the three Tcl 8 releases and exposes both `::tcl::array::for` and `::tcl::string::insert` only on Tcl 9.0 and 9.1. The narrow pre-existing C24 fix and command-gate owner cover that result.

C181 still differs in compiled local enumeration. C185 already rejects the ambiguous prefix but the Tcl 9 diagnostic lacks the supported `default` member. C184’s five search and statistics members are present from #3026. The remaining cases are the `default` member, legacy private array member visibility and qualified invocation arity where it needs C241.

The branch `codex/2.2.8-11-2545` is limited to C181, C184, C185 and C172. The C25 assembler work stays with chunk 13.

The candidate at `48dfcd8ad` passed all 43 TclVM parity fixtures in file
and stdin mode on the five pinned releases. This includes the existing
#3026 array-search regression, the C172 release cut, the private-member
inventory and prefix controls, and Tcl 9 default storage, alias and trace
cases. The ordered-locals CLI regression at `e22a8b6ab` matches all ten
native file/stdin pairs. The focused standalone C Tcl 9.0.5 oracle
passes `array_default_set_returns_empty`. The compiler change uses the
same registry release guard as the statement emitter. Chunk 13 cleared
that single substitution-emitter hunk in A13.5.

Qualified and compiled wrong-argument spelling remains dependent on
C241 and the clean merged replay of #3069. The broader #2545 issue is
open for that work and the other corpus owners, including C25 in #3065.

`make codegen` and `make rust-check` passed at `48dfcd8ad`. The generated
projections are current, and the explicit command-backing check passed
for all 393 core commands. The clean prep gate and fresh raw candidate
replay remain in progress.

The exact raw replay on `48dfcd8ad` matched all 16 TclVM array pairs and
all 16 ordered-locals pairs against five manifest pins and three archived
shells. The standalone array replay matched 8.4 and 8.5 in both entry
modes. On 8.6 and newer it reproduced missing qualified members and the
missing `TCL LOOKUP SUBCOMMAND n` code. `a1caea1ee` adds the narrow oracle
regression. The pinned Tcl 9.0.5 shell returns its expected tuple and the
old standalone build fails at `::tcl::array::set`.

`196f4e1d1` routes the existing standalone member implementations through
the qualified entry point and reports the typed miss from the existing
Tcl array ensemble release boundary. Retests and refreshed gates remain
pending. The broader standalone default read through a missing element
alias, pre-trace identity, array-element default setters and their
structured errors are recorded in the raw receipt for follow-up. The
qualified and compiler-generated argument spelling still waits for C241.

Fresh products at `196f4e1d1` match all 32 scoped comparisons for
qualified member inventory, ambiguous prefix and compiled `array for`.
This covers both runtimes, both entry modes and all eight references.
The separate standalone native oracle passes the other qualified member
operations on Tcl 9.0.5, and the fresh standalone binary matches the
same tuple on Tcl 9.0.5 and 9.1.0. Eight full Tcl 9 standalone tuples
still differ in the separately recorded array-default storage and trace
cases. See [the exact raw receipt](array-candidate-196f4e1d1.json) and
[the focused test](standalone-qualified-array-test.txt).

Both local gates and the fresh five-profile diagnostic probe passed on
`196f4e1d1`. `rust` advanced to `602becf29` before the PR opened. The
branch merged it at `40eac01c0`. The standalone qualified-ensemble oracle
passes again on the synced tree and the full gates are rerunning. The
upstream changes are BIG-IP dependencies and workspace checks with no
overlap in the array, variable, compiler or registry owners.

Published [PR #3218](https://github.com/bitwisecook/tcl-lsp/pull/3218)
at `40eac01c0fa2c73f9cf46e50d7eb21d0b78650c0`. Both local gates
passed at that exact head, with [30 smoke tests](prep-pr-40eac01c0.txt)
and the [393-command backing check](rust-check-40eac01c0.txt). The
[fresh CLI probe](published-cli-40eac01c0.json) reports five release
profiles and no freshness warnings. The earlier smoke link hit the
workspace disk limit and was repeated from a clean target. Independent
static review found no new issue in the scoped array command registration,
release gating or error-code correction. [GitHub review requested](https://github.com/bitwisecook/tcl-lsp/pull/3218#issuecomment-7887405120) · [CI](https://github.com/bitwisecook/tcl-lsp/actions/runs/50630206653)

Fresh TclVM and standalone executables from the published head matched
all 32 scoped dispatch comparisons and all 16 TclVM locals comparisons.
The full array fixture matches TclVM on all 16 rows. Eight broad
standalone Tcl 9 rows still reproduce the recorded storage and trace
differences. [Published array replay](array-published-40eac01c0.json) ·
[Published local-order replay](locals-published-40eac01c0.json)

[The element-alias review](element-default-review/README.md) verifies
that Tcl 9 permits the reported promotion of an undefined linked element
and records additional storage differences observed after promotion.

Two CI jobs on `40eac01c0` exposed fixtures that needed updating.
`array_bad_subcommand` omitted `default` from Tcl 9’s expected member
inventory. The standalone parity harness also received VM-only storage
and trace checks through the shared fixtures directory. The correction
keeps the shared array dispatch and basic default set/get in both
runtimes and keeps the full storage cases in a TclVM-only test. It
also retains the accepted undefined-element alias as a TclVM
regression under A00.34. The revised fixture snapshots matched all 24
pinned file and stdin comparisons. The branch includes mainline
`db753102c` and is rerunning publication gates. [Rust shard](https://github.com/bitwisecook/tcl-lsp/actions/runs/50630206653/job/156227838245)
· [Standalone CI](https://github.com/bitwisecook/tcl-lsp/actions/runs/50630206653/job/156227837944)
· [Pinned outputs](corrected-native-fixtures.json)

PR #3218 now publishes `cc02bb57b14ae02105e5d277ba9f0ed4d4a1e9ef`.
Both local gates, 30 smokes, 393 backings, five fresh CLI profiles and
both affected runtime suites passed on `26be92717`. Mainline
`294af8a9d` changed disjoint paths, and the Q05.5 merge preserves the
[candidate patch ID](publication-patch-id.txt). Exact review is clean
with the former element-alias thread resolved. Fresh published products
matched all 32 scoped shared cases, eight TclVM storage cases and
16 TclVM ordered-locals cases. The storage and arity residuals remain
open. [Exact published replay](published-replay-cc02bb57b.json) ·
[CLI probe](cli-probe-26be92717.json) · [Exact review](https://github.com/bitwisecook/tcl-lsp/pull/3218#issuecomment-7887405531)
· [Replacement CI](https://github.com/bitwisecook/tcl-lsp/actions/runs/50664037019)

## Independent replay

Use a clean checkout of the merge with fresh `target/debug/tclvm` and
`target/debug/examples/run_script` binaries. Source `scripts/dev/agent-build-env.sh`
before building. Set `AUDIT` to the audit checkout, `PINNED_TCL` to the
directory containing the five manifest shell binaries, and `ARCHIVED_TCL`
to the parent of the `core-8-6-16`, `core-9-0-4` and `core-9-1-b0` builds.
The paths below assume the product checkout is the working directory.

```bash
data=rust/tcl-vm/tests/data
replay="$AUDIT/notes/3013/chunk-11/replay.py"
python3 "$replay" . "$PINNED_TCL" "$ARCHIVED_TCL" /tmp/3218-array.json \
    --fixture "$data/tclsh_parity/array_ensemble.tcl"
python3 "$replay" . "$PINNED_TCL" "$ARCHIVED_TCL" /tmp/3218-locals.json \
    --fixture "$AUDIT/notes/2545/chunk-11/ordered-locals.tcl" --engine tclvm
python3 "$replay" . "$PINNED_TCL" "$ARCHIVED_TCL" /tmp/3218-storage.json \
    --fixture "$data/array_default_storage.tcl" --engine tclvm \
    --profile 9.0 --profile 9.1
```

The three commands give 32 array ensemble comparisons across both
runtimes, 16 TclVM local-order comparisons and eight TclVM Tcl 9 storage
comparisons. The runner executes each native reference afresh and records
stdout, stderr, exit status and the product SHA. All 56 matched when the
commands were checked on the published `cc02bb57b` head.
