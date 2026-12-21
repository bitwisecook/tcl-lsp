# C351 check on the merged release queue baseline

A fresh CLI from `033572f50c298ed5e0fb90f63aa8b43221aa874e` passed the diagnostic probe with `--require-fresh --show-suppressed` on the five Tcl dialects. The existing C351 runner matched all 675 original and rewritten outcomes across 27 fixtures, five pinned Tcl versions and five optimiser profiles. This includes the selected-frame alias variants, the eight archived C348/C349 fixtures and the seven #3001 controls. The comparisons include stdout, stderr, exit status and the Tcl completion code and result.

The fixture sets are the local [C351 witnesses](../repros), the archived `notes/release-2.2.8/3191/merged-3d01e59e/repros`, and `notes/3001/fixtures`. The runner and full instructions are in the [C351 receipt](../README.md).
