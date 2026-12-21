# Chunk 10 handoff for #3005

The [baseline](baseline.json) records stdout, stderr and process status from TclVM and the standalone native runner built at `ba89ac272`, compared with Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0. That head was the C234 candidate based on `rust` at `32922c361`. The [clean C234 merge replay](../../3027/merged/README.md) later verified cancellation on `c9321c731`. The standalone data here comes from `run_script`. Repeat the native and actual WASM artifact checks where the issue calls for both products.

| Finding | Baseline and follow-up |
| --- | --- |
| C45 | TclVM accepts the valid descendant paths, and its creation controls match for all five pins. The descendant transcript still differs in the built-in hidden command roster and legacy option lists. Test the path routes and the missing path errors independently of the roster. See the [descendant controls](../../2273/controls.tcl) and [creation regression](../../2276/regression.tcl). |
| C69 | In the [publication control](coroutine-publication.tcl), Tcl 8.6–9.1 reject a coroutine's missing qualified holder before the body runs or the namespace exists. Both Rust runtimes run the body and publish a namespace. Check the existing holder before creating or executing the coroutine. |
| C70 | The older VM report reproduces an alias and a rename that should be visible under a retained or dying namespace during the activation. Reproduce the lifecycle-local visibility and post-activation cleanup on the current two runtimes before editing the namespace owner. |
| C71 | Verified on the #3214 merge `34f97ae26`. Both native products pass the lexical alias control on all five pins. The matched WASM runtime also returns `relative 1 0`, matching C Tcl 9.0.5. The steward accepted the replay in A00.61. [Merged alias receipt](../../2275/merged-34f97ae26/README.md) |
| C72 | On all five pins, C and TclVM leave the destination namespace absent after a missing-source rename. The standalone creates it before validating the source. Keep rename callbacks and rollback controls alongside the guard. |
| C103 | TclVM fails both [source suspension](../../C103/suspended-source.tcl) and [overlap](../../C103/overlap.tcl) with `cannot yield: C stack busy` on the coroutine-capable pins. Standalone suspends and resumes but still differs in what `info script` sees in the source and caller, and after restoration. Extend the existing continuation owner. |
| C121 | The [option control](../../2273/c121-interp-option-gating.tcl) agrees on selected dispatch availability. Its full option error text differs on some pins. Re-run it after #3027, #3029 and #2269/#2275 merge before adjusting the remaining option table. |
| C123 | The standalone treats missing descendant paths as successful for `issafe`, `children`/`slaves` and `hidden`. A duplicate nested create reports the full path, a one-element list with a space prints incorrectly and a malformed list creates a child. Use the existing list parser for path elements, and share the create and lookup semantics without losing the missing/invalid distinction. |

The [child return control](child-bare-return-control.tcl) also shows an independent interpreter-boundary discrepancy. C returns `0 value` on all five releases. Both runtimes return `2 value` on the C234 review baseline, with the same result when cancellation is absent. The runtime child evaluation adapters need the top-level return settlement while preserving options for a genuinely re-entrant evaluation.

The [safe-child clock control](../../2275/safe-clock-review/safe-clock-alias-result.tcl) adds a related C121 checkpoint. The TclVM alias candidate keeps the pre-existing `clock` bridge and still refuses `interp target`. Pinned Tcl 8.5 and later publish `clock` as a removable child alias. Tcl 8.4 keeps a callable bridge with no alias token. The standalone #2275 review correction follows these release rules. Repeat the control with the fresh merged alias products before working on the TclVM option and safe-child bootstrap paths. [Candidate TclVM transcript](../../2275/safe-clock-review/safe-clock-db6235927-red.log)

Check the whiteboard for the latest interp and namespace owners before taking the remaining changes. The stores and exact command identities in #2269/#2275 are the current release alias work. These comparisons leave #3005 open.

[TclVM per-member compiler binding for configured ensembles](dict-ensemble-compiler-binding.md) tracks the additional compiled-callback precision control under the steward's Q10.8 split. Changed-map runtime dispatch and no-op/restored callback parity stay with C241.

[TclVM procedure usage for ordinary namespace ensembles](ordinary-ensemble-procedure-arity.md) tracks the ordinary user-ensemble wording under the steward's Q10.7 decision. The paired control verifies the built-in dict target and leaves the ordinary baseline for post-RC.

[TclVM usage wording through aliases](alias-usage-wording.md) tracks the Q10.11 direct and ordinary alias naming and its newly observable built-in mapped case. The clean mainline and candidate receipts retain functional set/get and exact error code controls.
