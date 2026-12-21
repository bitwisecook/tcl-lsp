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

The focused native and product replays are in progress.
