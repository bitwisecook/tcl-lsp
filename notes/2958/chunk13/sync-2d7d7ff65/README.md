# #3212 preparation on merged #3064

Checkpoint `2d7d7ff65868b64522a292cdc61e4d2d73de6a6d` merges actual
`rust` `618ac3d0f859f8ac98b3b7843ce65d350b04294a` into published
`ab898a89a0c4c73f9fb5633e2b703a284cfd1469`. The CLI conflicts retain all
18 tests from the two parents. The dialect resolution keeps the separate
Tcl 9.1 blank-next fact and the list, index and `info exists` facts.

The substitution conflict retains one nested replay marker and passes
the source-derived tokens and span through that same emitter. The two
typed list-index error arms compose with the landed runtime replay changes.
A read-only review checked the single-marker boundary and the token and
span propagation independently.

Both local gates passed, including the 30 prep smoke tests. The gated
checkpoint is pushed on `codex/2.2.8-13-2958-sync`. #3212’s published
branch stays on its old head while #3205 has its turn. The #3205 preview
showed disjoint candidate paths and the same stable patch ID. Recheck the
actual landed base before publication and require new exact CI and review.

- [Rust gate](rust-check.log) and [prep gate](prep-pr.log)
- [Pinned dependencies](bigip-pins.txt)
- [Merged baseline and candidate identity](rust-base.txt)
- [Candidate patch ID](patch-id.txt)

The fresh TclVM on this checkpoint matched all 77 #2958 comparisons and
all 65 inherited #3009 replay controls. All five CLI profile probes were
fresh. The live bytecode comparison retains the three pinned Tcl 9.1
layout witnesses and records both list and expression corpus samples
across all five shells.

All 223 compiler codegen tests, 18 CLI compile-verb tests, 37 TclVM CLI
tests, nine inherited replay/error-info tests and the focused typed
list-index error test passed.

- [#2958 TclVM replay](pinned-2958.log) and [#3009 controls](pinned-3009.log)
- [Live bytecode](bytecode-compare.txt) and [fresh CLI probe](fresh-probe.json)
- [Compiler tests](compiler-codegen.log), [CLI layout tests](compile-verbs.log),
  [VM CLI tests](vm-cli.log), [inherited VM tests](vm-3009.log) and
  [typed list index error test](vm-index-error.log)
