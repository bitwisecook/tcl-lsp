# #2142, group 6: the optimiser drops a store a write trace from a sourced file observes

The reopened case: `#2230` fixed the report's W210 and kept the `finally` store on the normal path, but a write trace a file
the procedure sources adds was not an observer. `trace.tcl` holds
`trace add variable f write {apply {{n1 n2 op} {upvar 1 $n1 v; puts $v}}}`; a sourced file runs in the procedure's frame.

| case | shape | Tcl 8.6.18 / 9.0.5 / 9.1.0 | base `tcl opt` (79857da2) | fix |
|---|---|---|---|---|
| t0 | proc: `source [file join … trace.tcl]; set f 0; try {error boom} finally {set f 1}` | `0`, `1`, `boom` | drops both (O126), prints `boom` | keeps both |
| t1 | as t0 with `source trace.tcl` (the reopened report) | `0`, `1`, `boom` | drops both | keeps both |
| t2 | top level: `source trace.tcl; set f 0; set f 1` | `0`, `1` | keeps (top level) | keeps |
| t3 | proc: `foo` (not a sourced file); two stores | `invalid command name "foo"` | drops both | drops both (stores never run) |
| t4 | trace in the procedure itself (seen) | `0`, `1`, `boom` | keeps | keeps |
| t5 | top level: `foo; set f 0; set f 1` | `invalid command name "foo"` | keeps | keeps |
| t6 | top level, no unseen code | `done` | keeps | keeps |
| t7 | proc: `source trace.tcl; set f 0; set f 1` | `0`, `1` | drops both | keeps both |
| t8 | proc: `set f 0; source trace.tcl; set f 1` | `1` | drops `set f 1` | keeps both |
| t9 | proc: `set f 0; set f 1; source trace.tcl` | nothing | drops `set f 0` | drops `set f 0` |

8.5.19 agrees up to `invalid command name "try"`. `red-oracle.txt` (base) and `green-oracle.txt` (fix): each rewrite run
under 8.5.19, 8.6.18, 9.0.5, 9.1.0 against the original; base mismatches on t0, t1, t7, t8; the fix mismatches only on
t3/t5, where the difference is the file name in the error trace.

Owner: `store_is_seen_elsewhere` (elimination.rs), shared by O109, O126 and the constant-store coupling in manager.rs, decides
whether anything besides an SSA read observes a store. It now takes `StoreObservers`, which adds unseen code run before
the store: a sourced file in a procedure, any unseen call at the top level, either earlier in the store's block or in a
block the site's block reaches over at least one CFG edge (a loop's stores after a file sourced later in its body). The
sites come from `ir_helpers::frame_unseen_call_sites`, the W210 unseen-call collection moved out of the diagnostics helpers
(`collect_unseen_call_sites` now calls it), so W210 and the optimiser agree on what code the module cannot see.

Red, then green (branch `claude/group6-2142`, base rust 6ece234d; red checks out the four source files, tests kept;
`red-green.txt`):

    cargo test -p tcl-compiler --test optimiser a_store_after_a_sourced_file_may_fire_its_trace   red FAILED (`set f 0 may fire a trace: [O126, O126]`); green ok
    cargo test -p tcl-cli --test value_transfers_cli opt_keeps_a_store_a_sourced_trace_observes   red FAILED; green ok

Corpus (`notes/2335/group6/corpus.txt`, 141 files; `tcl opt --dialect tcl8.6`, rewrite counts by code, base 79857da2 vs fix):
one file changes (`corpus-opt.txt`). `tcllib-2.0/modules/json/tests/support.tcl` loses 16 O109 rewrites: top-level
`set ERR(escape*-critcl) …` / `set FAIL(escape*) …` after `foreach f [TestFilesGlob …] {…}`. `TestFilesGlob` is defined by
tcllib's test harness, not this file, so it is unseen code at the top level and the stores now stay.

Side finding, not this issue's owner (`side-finding/`): those 16 base rewrites were wrong for a different reason. A
top-level literal element store after a loop that stores a computed key of the same array is removed as an O109 dead store
though nothing overwrites it and another file can read it. `e3.tcl` (`foreach f [glob -nocomplain *.err] {set ERR($f) x};
set ERR(a-tcl) 2; set ERR(a-c) 3; set ERR(b-tcl) 5`): base and the fix both remove `ERR(a-c)` and `ERR(b-tcl)`
(`e3.B.opt.tcl`); a driver that sources the file and prints `[lsort [array names ERR]]` prints
`a-c a-tcl b-tcl x.err y.err` from the original and `a-tcl x.err y.err` from the rewrite on 8.4.20, 8.6.18, 9.0.5, 9.1.0.
With a reader in the same file nothing is removed. No open issue found (search: O109 array element dead store).
