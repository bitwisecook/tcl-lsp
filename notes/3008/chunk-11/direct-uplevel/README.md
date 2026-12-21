# Literal uplevel with expanded arguments and nested eval

Independent review found that expanding the level word dropped the trailing literal body's location. Tcl 8.5 also preserves the nested literal body through a direct `eval`, while Tcl 8.6 and newer compile that body separately. The quoted dynamic `eval` command exercises the runtime dispatch arm. The literal command exercises the inlined body, where TclVM otherwise kept too much of the file context on 8.6 and newer. The expanded-body control has no literal location on any release.

The regressions are staged at `c54069de4` and `fd2025f1d`. [Fail-first test](fail-first.txt) and [native comparison](red-replay.json) preserve the two newly observed discrepancies. The raw replay uses the test-only `fd2025f1d` tree and the product executable built immediately before that second fixture edit, with identical runtime sources. The raw results use the four applicable primary Tcl pins over file, stdin and explicit-source entry.

The older PR head `36255ab63` also failed the no-libtommath runtime test and Rust doctest build. Standalone retained the filename using an owning reference declared in the optional expression module. The failing compiler annotations name the unconditional interpreter storage and call sites. [Runtime CI](https://github.com/bitwisecook/tcl-lsp/actions/runs/50625710282/job/156213474592) · [Doctest CI](https://github.com/bitwisecook/tcl-lsp/actions/runs/50625710282/job/156213474560)

Local `make runtime-rust-test-no-tommath` reproduced the ten E0433
failures. The correction moves the retained object reference into the
unconditional object module and preserves the expression-facing API.
The two frame witnesses use `switch` so they can run in the fallback
build. Both complete standalone suites at `99638f204` then passed, with
881 tests without libtommath and 1,049 with it. Standalone Clippy and a
separate static review of object lifetime and API compatibility passed.
[Fail-first build](fallback-red.txt) · [Fallback suite](fallback-tests.txt)
· [Normal suite](standalone-tests.txt)

Two additional frame corners are recorded in [this separate probe](additional.tcl).
An expansion after the literal body can contribute zero words, preserving
the native location. This path needs expansion-origin transport rather
than matching expanded strings. With `interp debug {} -frame 1`, pinned
8.5, 8.6 and 9.0 preserve a compiled literal argument’s location. Tcl 9.1
and TclVM both omit that location for the probe. The [raw outputs](additional)
record the TclVM behavior on all four applicable profiles. They are
further C106 controls beyond the direct-file corrections.

The corrective candidate `db999d54c` matched the earlier 12 expanded
level and nested eval cases and passed all 39 CLI tests. A second
independent review found that a multi-command substitution creates a
shared activation. The inlined eval can be in the parent activation,
so checking only the current instruction’s unit still leaks file
provenance on Tcl 8.6 and 9.x. The new control at `4e38e2c75` records
the three exact failing direct-file rows against the pre-fix binary.
The staged follow-up reads the same region metadata through shared
substitutions. [First corrective replay](replay-db999d54c.json) ·
[Shared-substitution fail-first replay](shared-substitution-red.json)

After 10 and 13 cleared the shared lookup, `1a9a48e39` delegated the
existing executor query to the common reader. The paired Rust and
smoke gates, 39 TclVM CLI tests, 12 direct-file/stdin/source comparisons,
and five fresh CLI profiles passed. The expanded 244-case replay keeps
six documented standalone example-runner stderr differences with frame
output and exit status matching all references. [Direct replay](replay-1a9a48e39.json)
· [Full replay](full-replay-1a9a48e39.json)

The old publication’s shard 2/5 failed because a dispatch fixture still
listed `frame` as unavailable. The updated fixture checks that the
implemented member returns the current frame count and retains the
other unsupported-member checks. The branch includes mainline
`db753102c` and is rerunning publication gates. [Old CI failure](https://github.com/bitwisecook/tcl-lsp/actions/runs/50625710282/job/156213475005)

## Independent replay

Build fresh `target/debug/tclvm` and `target/debug/examples/run_script`
binaries from the clean merge. Source `scripts/dev/agent-build-env.sh`
before building. In the product checkout, use the manifest Tcl shell
directory `PINNED_TCL`, archived build parent `ARCHIVED_TCL`, and audit
checkout `AUDIT`.

```bash
notes="$AUDIT/notes/3008/chunk-11"
python3 "$notes/direct-uplevel/replay.py" . "$PINNED_TCL" /tmp/3216-uplevel.json
python3 "$notes/replay.py" . "$PINNED_TCL" "$ARCHIVED_TCL" /tmp/3216-full.json
```

The first command expects 12 exact comparisons for file, stdin and source
entry. The second records 244 comparisons. The six established strict
differences are C107 file-entry stderr on standalone. Compare the full
receipt against [the published reference](../replay-1f10e4919.json), which
preserves the stderr differences, matching stdout and matching exit
status for each of those six cases. The small runner reproduced all 12
native results and detected the frame differences on the separate
`cc02bb57b` baseline.
