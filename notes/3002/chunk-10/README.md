# Chunk 10 handoff for #3002

The [baseline](baseline.json) records stdout, stderr and process status from TclVM and the standalone native runner built at `ba89ac272`, compared with Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0. That head contains C234 on top of `rust` at `32922c361`. It predates the package candidate. The scripts are [package-command-controls.tcl](package-command-controls.tcl) and [loader-errors.tcl](../../c44/ordinary-errors/loader-errors.tcl). Run each script in a fresh interpreter at the matching release pin.

| Finding | Baseline and follow-up |
| --- | --- |
| C44 | The standalone leaves the wrong provided version behind when a loader raises an error and drops callback frames. TclVM matches the ordinary error fixture on 8.5–9.1, with an extra invocation frame on 8.4. Re-run both the [ordinary](../../c44/ordinary-errors/loader-errors.tcl) and [loader completion](../../c44/loader.tcl) controls after C87 merges. The C87 candidate shares selected-loader cleanup and adds the standalone callback frames. |
| C79 | `package versions` follows loader registration order and yields an empty list for a provided-only name. Standalone sorts the baseline entries and TclVM includes the provided-only version. Recheck after C83's shared loader index merges. |
| C80 | TclVM accepts extra words for `package names`. Release-specific `vsatisfies` and `present` wrong-argument messages differ between the runners and C. Keep the release forms in the registry and route them through the existing command adapters. |
| C81 | For `package present absent 2.0`, C includes `2.0` in the missing-package text. Both products drop the version. The baseline records the release-specific error codes too. |
| C84 | Tcl 8.4 rejects `package ifneeded trial 1.2a1 {}` with `expected version number but got "1.2a1"` and `NONE`. Both products accept it. Check the release-specific parser, then re-run C83's equivalent-version and re-pin vectors. |
| C118 | Tcl 8.5–9.1 supports `package prefer`. Standalone returns the unsupported error from the C101-era adapter. C82 now has a candidate for the underlying preference latch and loader selection. Use that latch for the public getter and setter, following the release-specific arity, validation and error codes in the baseline. |

The release package work is in `codex/2.2.8-10-2189` and documented in the [C82, C83 and C87 receipt](../../2189-c82/chunk-10/README.md). Branch for this issue from current `rust` after checking the merged package changes. These comparisons leave #3002 open.

On clean merged `7d0474922` (#3219), the C82 standalone loader-selection control matches C Tcl. The separate C118 public `package prefer` still returns the documented unsupported error on the 18 direct original and lifecycle probes. TclVM now matches the pinned references on those same probes. The archived results retain stdout, stderr and exit status for both entry modes. [Merged package replay](../../2189-c82/chunk-10/merged-7d0474922/README.md)
