# #2953 / C221 optimiser integration

The product regression at `4a49c9e88`, based on `rust` `fdeecbe76`, was red on pinned Tcl 8.4.20. `full` removed `set s 1` and the sourced replacement for `set` printed `2`, `2` in place of `1`, `2`, `2`. See `fail-first.log`. The baseline diagnostic was checked on all five pinned dialects with `tcl_probe.py diag --show-suppressed --require-fresh`.

The integration branch merges chunk 01's binding checkpoint `9c1b6de36`. It supplies the existing CFG `rebound_command_bindings` guard that protects the original store. Both audited libraries are unread by `tcl opt`, so both keep the store. The CLI test also retains the pre-existing optimisation controls without a `source`.

See [exact fixtures](../../release-2.2.8/c221/README.md). For stdout, stderr, exit and Tcl completion code/result, use the chunk 03 [replay script](../../3198/chunk03/replay.py) and pass `notes/release-2.2.8/c221/repros/{rebound,control}/main.tcl` as the fixtures.

On `8b8c01360`, the clean CLI candidate matched all **50/50** outcome comparisons (two libraries × five profiles × five pinned Tcl patches). The baseline matched **40/50**, with all ten failures in `full` and `aggressive` with the rebound library. The focused CLI regression and the no-source optimisation control passed. The next integration head, `977289c03`, also adds 01's W220 guard and diagnostic regression.

On `c29d927f6`, the optimiser still matched **50/50** comparisons. The fresh CLI diagnostic replay matched **20/20** W220 expectations: no warning in either sourced library fixture, one warning in each package-only and no-source control on all five Tcl dialects. The workspace read-and-prove control remains open with chunk 01 under A01.66. A relative `source lib.tcl` is resolved against Tcl's runtime working directory and remains conservative.
