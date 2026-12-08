# BPF007 source positions

GitHub closed #2378 as completed on 6 November 2026. Labels are bug, compiler and ebpf. Commit 171fb40cb records the earliest loop span at the shared BPF lowerer, with an existing back-edge source fallback. An old CLI binary returned the expected position in five cases, including loop order and an outer loop with a nested loop. That binary provenance does not establish its source revision.

The staged command builds the current product, records the exact Git revision and hash, and runs the five positioned checks with the public `bpf-tcl check` command. It has no structured diagnostics option. The Tcl interpreter does not check BPF eligibility or diagnostic placement. No newly built BPF binary or current product result is recorded here yet.

The completed revision-matched build at `210dfb2a6` passed five positioned errors and the acyclic product control. The shared lowerer unit passed the no-loop-node fallback. Exact binary and case receipts are in product-verification/.
