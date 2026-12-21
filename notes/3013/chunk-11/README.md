# Chunk 11 restart for #3013

Fresh TclVM and standalone builds at `fdeecbe762a4981629f829de5ce46744e757602c` were compared against Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0 by file and stdin. The regressions assemble the issue's qualified, self-upvar, trace-only listing, element alias and last scalar alias controls. Both runtimes have at least one mismatch on each of the ten release/entry pairs. [Raw baseline](baseline-replay.json)

- TclVM uses the 9.x qualified lookup path in the 8.x profiles, rejects existing self-upvar with the wrong error and silently accepts a missing self-target. It lists a trace-only namespace variable and keeps the undefined scalar after its final alias goes away.
- Standalone resolves the qualified controls and releases the final scalar alias as Tcl does. It accepts self-upvar, lists a trace-only namespace variable and retargets an element alias after the array is destroyed, including overwriting a new array at the same path.
- Both runtimes create a missing array for an element alias, as native Tcl does. #3026 supplied that part of the C190 behavior.

The fail-first shared fixture is committed at `ed2ac0c5e` on `codex/2.2.8-11-3013`.

The candidate at `e49e7d93f` matches both runtimes against eight C Tcl
patchlevels in file and stdin mode, for 32 comparisons. The five manifest
pinned shells are 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0. The archived
additional references are 8.6.16, 9.0.4 and 9.1b0. Use `replay.py` from this
directory for the exact stdout, stderr and process-status comparison.
The diagnostic witness uses `tcl_probe.py diag --require-fresh
--show-suppressed --oracle --json` in all five dialects.

The final controls also cover retaining an existing scalar alias through a
redundant upvar, detached element trace identity, and unset callbacks for
undefined cells, including replacement registration. C268 tracks Tcl 9's
callback name spelling and is separate in #3077.

The local publication candidate `61e78e28e` adds existing test assertions
for the typed unset result. Its product code is identical to the replayed
`e49e7d93f`. The exact rust-check passed before the initial prep-pr smoke
build exhausted the executor disk. The local targets were cleaned. The
compact rerun uses `CARGO_PROFILE_TEST_DEBUG=0`; all tests and checks remain
enabled.

Published [PR #3213](https://github.com/bitwisecook/tcl-lsp/pull/3213)
at `61e78e28eec78090dcfb5f68cfd843115952ef1f`, synced to `fdeecbe76`.
`make rust-check` and compact `make prep-pr` passed on that tree,
including all 30 smoke tests and command backing for 393 commands.
The exact
published diagnostic probe is marked fresh in all five dialects.
GitHub CI and review are pending. The post-RC runtime order holds the
merge and clean merged replay.

Exact-head Codex review on `61e78e28e` completed with zero findings.
The settled LSP probe returned zero diagnostics for the focused qualified
alias control from the same fresh server. The longer runtime witness
exceeded the probe's 15-second diagnostics window both in the fixture
folder and in isolation, so LSP only has a settled result for the focused
control. All five CLI/native oracle runs for the longer witness complete
successfully.

The compact rebuild at the exact published `61e78e28e` passed the full
32-execution candidate replay again. The original exact-head Rust gate
preceded the workspace-full failure. Its redundant compact rerun was
stopped after the successful prep-pr to give the remaining touched-crate
suites disk and CPU capacity.

The full standalone owner suite on `61e78e28e` caught a TclOO `info consts`
regression (785 unit tests passed, one failed). The archived control
[tcloo-constant-alias.tcl](tcloo-constant-alias.tcl) returns `{} 1 9` in
Tcl 9.0.5, Tcl 9.1.0 and TclVM. The published standalone candidate returned
`X 1 9`, exposing a global alias as an instance constant. Correction
`af1726ba0` keeps the automatic projection’s direct object cell. The
corrected standalone suite passed all 1,064 tests. Its exact publication
gates are running.

Both corrected products at `af1726ba0` also matched all 32 file/stdin
comparisons across eight C Tcl releases. The standalone TclOO alias
control matches `{} 1 9` on 9.0.5 and 9.1.0. The corresponding VM test
passes. The published predecessor’s standalone CI job reproduced the
same `info consts` failure caught during the local run.

[Corrected runtime replay](corrected-replay.json) ·
[Prior CI failure](https://github.com/bitwisecook/tcl-lsp/actions/runs/50620064179/job/156195577438)

The corrective head `af1726ba0d69101f16e2a221e749fa10b1d5db62` passed
both local gates and all 30 smokes and was fast-forwarded on PR #3213.
The [exact diagnostic probe](cli-probe-af1726ba0.json) and
[settled alias probe](lsp-probe-af1726ba0.json) used fresh binaries.
The latter publishes zero diagnostics. Exact-head review and CI were
requested again. The runtime merge and clean replay follow post-RC order.

`make runtime-rust-test-no-tommath` at `af1726ba0` passed all 872 tests.
The previously failing `info_consts_includes_only_tcloo_instance_links`
passes in that same CI build configuration. Exact-head Codex review is
clean. [No-libtommath results](no-tommath-af1726ba0.txt) ·
[Corrective CI](https://github.com/bitwisecook/tcl-lsp/actions/runs/50624564963)

The corrective publication passed all eight required CI checks. Keep
the clean exact-head evidence for the post-RC queue. Sync the branch
to its eligible mainline base and replay after the merge.
[Issue status and exact CI](https://github.com/bitwisecook/tcl-lsp/issues/3013#issuecomment-7891868138)

## Independent replay

Build fresh `target/debug/tclvm` and `target/debug/examples/run_script`
binaries from the clean merge. Source `scripts/dev/agent-build-env.sh`
before building. In the product checkout, use the manifest Tcl shell
directory `PINNED_TCL`, archived build parent `ARCHIVED_TCL`, and audit
checkout `AUDIT`.

```bash
notes="$AUDIT/notes/3013/chunk-11"
python3 "$notes/replay.py" . "$PINNED_TCL" "$ARCHIVED_TCL" /tmp/3213-linked.json
python3 "$notes/replay.py" . "$PINNED_TCL" "$ARCHIVED_TCL" /tmp/3213-tcloo.json \
    --fixture "$notes/tcloo-constant-alias.tcl" --profile 9.0 --profile 9.1
```

The linked-variable control expects 32 exact comparisons across both
runtimes. The TclOO control expects `{} 1 9` on both runtimes and in both
entry modes for each Tcl 9 build, for 16 exact comparisons. Each receipt
records the product SHA and fresh native output.
