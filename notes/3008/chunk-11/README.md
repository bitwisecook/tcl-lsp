# Chunk 11 script and frame baseline

Fresh TclVM and standalone products at rust `fdeecbe762a4981629f829de5ce46744e757602c` ran archived controls in file and stdin mode on Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0. The replay records stdout, stderr and process status for each run.

C95’s original command lookup and the stale-import control agree in both engines in all 40 comparisons. C122’s interpreter lookup agrees in TclVM in all ten. This validates the existing owners. No repair is needed for those archived cases.

The source/unknown fixture reproduces C96 and C171 in both runtimes across the five pinned releases. The C97 main script witness agrees in standalone and differs in TclVM. The script identity, direct source, method provenance and continued procedure controls confirm the remaining release and entry-mode distinctions. Controls that use newer commands can produce an expected refusal on older releases. See the raw rows for those differences.

The product branch is `codex/2.2.8-11-3008`.

The candidate patch at `4ed28782c` includes C106 command-frame transport,
C97/C104 retained filename objects, and direct substitutions for C105/C108.
The exact standalone focused info suite passed 23 tests before the final
VM-only integration. The standalone provenance worktree matched C107 and
C230 in all 24 native file, stdin and source comparisons. The isolated
TclVM frame worktree matched 12 pinned comparisons and passed all 64 CLI
tests before integration. The combined compact rebuild is in progress.

`replay.py` runs the archived controls across all five manifest shells plus
8.6.16, 9.0.4 and 9.1b0. It records both engines where the finding applies
and compares stdout, stderr, and process status. The initial integrated
run at `ba3449fb4` matches 238 of 244 exact tuples. The six differences
are all direct-file C107 runs. The received frame metadata, stdout, and
status match in every case. `run_script` reports `error: witness` on
uncaught file errors as documented in its dev-runner formatting policy,
while the C shell prints the complete error stack. The explicit source
cases match byte for byte, and the raw receipt keeps all six differences.

Independent review against the manifest Tcl shells also found explicit
empty overrides in direct command frames, cwd changes after setting a
relative filename, and the original file object observed inside compiled
source. The candidate update for those cases is in progress.

The integrated filename review candidate is `36255ab63`. Final regressions
cover explicit empty overrides, cwd changes, the original source argument
inside compiled evaluation, and source failures before evaluation. TclVM
passed 38 CLI tests. Standalone passed 793 unit tests, both source-frame
regressions and the shared Tcl parity test. The shared path suite passed
11 tests. Both fresh products matched all 12 new direct/compiled filename
comparisons across the manifest 8.6, 9.0 and 9.1 references.

The exact eight-release replay again matched 238 of 244 raw tuples. Its
six direct C107 example-runner stderr differences have matching frame
output and exit status. [Exact replay](candidate-replay.json) and
[filename review cases](filename-review-replay.json) preserve both forms.
[Additional C106 frame probes](frame-followups/README.md) are tracked
[on #3008](https://github.com/bitwisecook/tcl-lsp/issues/3008#issuecomment-7886118344).
The issue stays open after the scoped PR’s replay under the steward’s
Q11.11 decision.

`make rust-check` passed at `36255ab63`, including workspace and
standalone Clippy, registry drift and the backing check for all 393
commands. `make prep-pr` is running in its isolated target.

Published [PR #3216](https://github.com/bitwisecook/tcl-lsp/pull/3216)
at `36255ab6329eb204f39ac6b5560806ec60e88244`, synced to `fdeecbe76`. Both local gates passed, including all 30 smokes. The
[fresh CLI probe](published-cli-36255ab63.json) covers all five manifest
profiles. Exact review and CI are pending under the post-RC runtime hold.

The [settled LSP script control](published-lsp-36255ab63.json) reports zero
diagnostics from the fresh server on the input [script](lsp-script-context.tcl).

PR #3216 now publishes `1f10e491931f4c5e802fefa6713a48d7d2006d43` on
mainline `294af8a9d`. Both local gates, 30 smokes, 393 backings, 83
TclVM info tests and all five fresh CLI profiles passed at `8b5465a9c`.
The later ordinary sync contained no overlapping paths and left the
[candidate patch ID](publication-patch-id.txt) identical under Q05.5.
The old `info_unimplemented_subcommands_error` expectation was
corrected to cover the implemented `info frame` member. The standalone
build and witnesses pass with and without libtommath. [Fresh CLI](cli-probe-8b5465a9c.json)
· [Rust gate](rust-check-8b5465a9c.txt) · [Smoke gate](prep-pr-8b5465a9c.txt)

Fresh products from the exact published head again matched 12/12
literal-frame comparisons and 238/244 raw results. All six remaining
differences have matching frame output and exit status, with different
standalone example-runner stderr. [Frame controls](direct-uplevel/replay-1f10e4919.json)
· [Broad replay](replay-1f10e4919.json) · [Issue evidence](https://github.com/bitwisecook/tcl-lsp/issues/3008#issuecomment-7892100822)
· [Exact CI](https://github.com/bitwisecook/tcl-lsp/actions/runs/50662870741)
