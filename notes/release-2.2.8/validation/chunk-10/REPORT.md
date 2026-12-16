# Chunk 10 independent validation: #3029 (`interp bgerror`) and #3027 (`interp cancel`)

Validator run 2026-12-16. Nothing was rebuilt; no product code was edited; nothing was committed or posted.

## Verdicts

| Item | Verdict | Summary |
|---|---|---|
| #3029 / C235, PR #3054 (`5fef6418`) | **PARTIAL** | The chunk's counts reproduce exactly. Core delivery semantics match C in both runtimes. There are four new divergences: one in the standalone runtime only (N2), two in both runtimes (N3, N4) and one in TclVM only (N5). Separately, a defect that predates the fix (P1) is still present. |
| #3027 / C234, PR #3050 (`c9321c73`) | **PARTIAL** | The chunk's counts reproduce exactly. Catch, try/trap, loops, safe children, alias hops, self-cancel, result words, errorCode and `-level` all match. New bug N1: an `-unwind` cancel of an idle child is sticky in C 8.6–9.1 but one-shot in both runtimes. |

## Binaries

| Binary | mtime (UTC) | sha256 |
|---|---|---|
| `/home/user/rc/target/debug/tclvm` | 2026-12-16T20:28:11Z | `86ed0790…10f8aa` |
| `/home/user/rc/target/debug/examples/run_script` | 2026-12-16T20:30:20Z | `ed0bfe5b…65b0cb` |

`/home/user/rc` is detached at `c9321c7312`, which contains both merges. The C references are `~/.local/bin/tclsh{8.4,8.5,8.6,9.0,9.1}`, which report 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0.

## Method

`run.py` copies each fixture into a fresh scratch directory and runs it with a 15 s hard timeout, once per release. It runs each C release, `tclvm --tcl-version X.Y` and `run_script --tcl-version X.Y`, and compares each product's stdout, stderr and exit status to C Tcl of the same release.

Each row is classified as one of three kinds:

- `exact`: stdout, stderr and status are all identical.
- `known-preexisting`: the row matches once two known, older differences are normalised away. The first is the `interp` bad-option list and its errorCode (products give `NONE` where C gives `TCL LOOKUP INDEX option X`). The second is the uncaught-error stderr format: the standalone runtime prints `error: msg`, and TclVM omits `invoked from within "<child> eval …"` frames.
- `mismatch`: any other difference.

Reproduce with:

```sh
cd /home/user/audit/notes/release-2.2.8/validation/chunk-10
N=/home/user/audit/notes; R=/home/user/rc/rust/tcl-vm/tests/data/tclsh_parity
python3 run.py --out results.json \
  bg-orig=$N/2936/controls/default-bgerror-control.tcl bg-orig=$N/3029/bgerror-variants.tcl bg-orig=$N/3029/bgerror-idle.tcl \
  bg-tree=$R/child_background_events.tcl \
  cancel-orig=$N/2936/controls/interp-cancel-control.tcl cancel-orig=$N/3027/interp-cancel-{variants,depth,unwind}.tcl \
  cancel-review=$N/3027/review/interp-cancel-eval-controls.tcl \
  cancel-review=$R/interp_cancel_{compiled_catch,compiled_phases,completion,inline_stack,unwind_options}.tcl \
  cancel-tree=$R/child_background_events.tcl \
  $(for f in fx/bg*.tcl; do printf 'bg-new=%s ' $f; done) $(for f in fx/cn*.tcl; do printf 'cancel-new=%s ' $f; done)
```

(The run used the expanded paths; the brace form above is shorthand.)

## Counts

| Group | Rows | Exact | Known pre-existing | Mismatch | Chunk claim |
|---|---|---|---|---|---|
| bg-orig (reported control + variants + idle) | 30 | 28 | 2 (8.4 option lists) | 0 | 38/40 with tree ✔ |
| bg-tree (`child_background_events.tcl`) | 10 | 10 | 0 | 0 | 10/10 ✔ |
| cancel-orig, 8.6–9.1 | 24 | 24 | 0 | 0 | 24 ✔ |
| cancel-orig, 8.4/8.5 | 16 | 2 | 14 | 0 | "refuse with existing lists" (see note) |
| cancel-review (6 controls) | 60 | 60 | 0 | 0 | 60 ✔ |
| cancel-tree | 10 | 10 | 0 | 0 | 10 ✔ |
| **bg-new** (12 new fixtures) | 120 | 52 | 16 | **52** | n/a |
| **cancel-new** (12 new fixtures) | 120 | 51 | 41 | **28** | n/a |

Note on the cancel-orig rows for 8.4 and 8.5: the chunk's log records only the control fixture for those releases. Running all four originals there shows the refusals differ from C in two more ways besides the option list: the errorCode (`NONE` against `TCL LOOKUP INDEX option cancel`) and the uncaught-error stderr shape. Both are generic `interp` behaviour from before the fix; `interp bogus` shows the same.

New fixtures that match C exactly in every release where the feature exists:

- **bgerror:** `bg02` (break or continue from the handler), `bg04` (empty or whitespace handler), `bg07` (nested `vwait` inside the handler), `bg10` (multi-word or namespaced prefix, reset to `::tcl::Bgerror`).
- **cancel:** `cn01` (plain against `-unwind`), `cn02` (catch, try, trap `{TCL CANCEL}`, finally), `cn05` (`while`, `foreach`, loop in a proc), `cn06` (safe child), `cn07` (alias hops, grandchild), `cn09` (self-cancel), `cn12` (a running `-unwind` recovers).

## Mismatch table

All rows are in `results.json`. "Rows" counts product×release pairs.

| ID | Item | Fixtures (rows) | Runtimes / releases | Cause | Predates fix? |
|---|---|---|---|---|---|
| **N1** | cancel | cn03 (6), cn04 (6), cn11 (6) | both, 8.6–9.1 | `-unwind` cancel of an idle child is sticky in C, one-shot in products | No: new in #3050 (option was refused before) |
| **N2** | bgerror | bg05 (4), bg09 (5), bg12 (5) | standalone, all releases | child event run by the parent's `update` loses the `while executing "error …"` frame | No: the tree pump was added by #3054 (review found the parent `update` did not run child events) |
| **N3** | bgerror | bg01 (8) | both, 8.5–9.1 | "error in background error handler:" report omits `invoked from within "h first {…options}"` | Partly: before the fix, TclVM swallowed handler errors and standalone had no custom handlers |
| **N4** | bgerror | bg06 (8) | both, 8.5–9.1 | after the handler deletes its interp, C still tries the queued reports and prints two "attempt to call eval in deleted interpreter" reports; products drop them silently (stderr only) | No: new delivery path |
| **N5** | bgerror | bg03 (4) | TclVM, 8.5–9.1 | child command `c bgerror ?prefix?` refused (`bad option "bgerror": must be debug, eval, …`) | Yes: `CHILD_OPTIONS` (blame `9f6a92ee`) deliberately omits alias/aliases/bgerror; related to open #2275. #3054 did not close the gap |
| P1 | bgerror | bg08 (8), bg11 (10) | both, all releases | an `after` script ending in `return -code error`, `break`, `continue` or a custom code is not reported | Yes: `5fef6418^1` `run_event` reported only `Code::Error` in both runtimes |
| P2 | cancel | cn08 (8) | both, 8.5–9.1 | parent `-errorinfo` lacks `invoked from within "c eval $s"`; the same happens for `c eval {error plain}` | Yes: generic |
| P3 | cancel | cn10 (2) | 8.4 standalone, 8.5 TclVM | frame wording in the background stderr for a refused alias target | Yes: generic |

Total: 52 bg-new and 28 cancel-new mismatches. All 80 are accounted for above.

## New bugs, minimal repros

### N1: `interp cancel -unwind` of an idle child is not sticky (both runtimes, 8.6–9.1)

```tcl
interp create c
interp cancel -unwind c
puts [list 1 [catch {c eval {list a}} r] $r]
puts [list 2 [catch {c eval {list b}} r] $r]
```

C 8.6.18, 9.0.5 and 9.1.0 print `1 1 {eval unwound}` and `2 1 {eval unwound}`. Later evals, `interp eval`, aliases into the child and further plain cancels also keep reporting `eval unwound`. TclVM and the standalone runtime print `2 0 b`. A plain (non-unwind) idle cancel is one-shot in C, and the products match that case. Fixture: `fx/cn11_idle_unwind_sticky.tcl`. Not covered by the chunk's controls. `cn12` shows that an *active* `-unwind` does recover in C, and the products match.

### N2: standalone loses errorInfo frames for child events run by the parent `update`

```tcl
interp create c
c eval {after 0 {error parent-update}}
update
```

C and TclVM write `parent-update\n    while executing\n"error parent-update"\n    ("after" script)` to stderr. The standalone runtime omits the middle two lines. With a legacy `bgerror` proc in the child, `$::errorInfo` is also short, so the difference shows up on stdout (`bg05`). A child running its own `update` is correct. Fixture: `fx/bg12_child_errorinfo_via_parent_update.tcl`.

### N3: the report of an error raised by the handler is missing the handler-call frame (both)

```tcl
proc h {m o} {error boom}
interp bgerror {} h
after 0 {error first}
update
```

C ends the stderr report with `invoked from within\n"h first {-code 1 -level 0 …}"`. Both products stop after `(procedure "h" line 1)`. Stdout ordering matches. Fixture: `fx/bg01_handler_errors.tcl`.

### N4: queued reports after a handler deletes its interp (both; stderr only)

See `fx/bg06_handler_deletes_interp.tcl`. Stdout and status match. C prints two "error in background error handler: attempt to call eval in deleted interpreter" blocks; the products print nothing. This is low severity, and dropping the reports is arguably the saner behaviour.

### N5: TclVM child command lacks `bgerror`

```tcl
interp create c
puts [c bgerror]
```

C 8.5–9.1 prints `::tcl::Bgerror`. TclVM errors with `bad option "bgerror": must be debug, eval, expose, hide, hidden, issafe, invokehidden, limit, marktrusted, or recursionlimit`. That list also wrongly includes `set`, a separate gap from before the fix. `interp bgerror c ?prefix?` works.

### P1 (predates the fix): non-error completion codes from `after` scripts are dropped

```tcl
proc bgerror m {puts [list legacy $m]}
after 0 {return -code error x}
after 0 {break}
update
```

C 8.5–9.1 prints `legacy {command returned bad code: 2}` and `legacy {invoked "break" outside of a loop}`. C 8.4 prints `legacy x` and `legacy {}`. Both products print nothing.

## Incidental (outside chunk 10, from before the fix)

- Standalone `interp alias {c g} name {} target` fails with `could not find interpreter "c g"`, even though `interp eval {c g}` works. Found while writing `cn07`; the fixture now uses two alias hops instead.
- Bad-option lists for `interp`: TclVM drops `aliases` and `target`, and the standalone runtime drops `share` and `transfer`. Both give errorCode `NONE` where C gives `TCL LOOKUP INDEX option X`. This applies in every release.

## Files

- `run.py`: the runner (standard library only, per-run timeout, classification).
- `results.json`: binaries, summary and every row with raw C and product output.
- `fx/`: 12 bgerror fixtures (`bg01`–`bg12`) and 12 cancel fixtures (`cn01`–`cn12`).
