# Script caller facts collide with a procedure named top

The explorer reports caller-literal evidence collected by the compiler's shared unit-scope scan. For `top.tcl`, the captured `tcl explore FILE --json --dialect tcl8.6` output omits `::helper` and marks the first argument of `::other` nonuniform. Renaming the procedure to `top2` restores uniform `A` and `B` for the corresponding helpers. The captured binary predates verification of the dedicated fix. Both fixtures exit zero, print `A` and `B` on separate lines, and leave stderr empty under C Tcl 8.6.18 and 9.0.5.

`collect_module_scope_var_facts` inserts the script under the synthetic `::top` key and then overwrites that slot with facts from the real procedure. The scan uses those facts for the script's variable-built command. The affected layer is `rust/tcl-compiler/src/unit_scope.rs`, shared by the local and project caller scans. Carry a typed caller identity with each CFG and keep command resolution context separate so the scans and the fact table agree without another walk or copied scope names. The evidence here demonstrates wrong caller metadata.

The test-first draft covers the explorer output and project-wide caller scan. It also checks that a root script call to `top` is recorded as an ordinary call. The separate implementation draft carries the same borrowed caller key through fact collection and both scans. It reuses the existing traversals and removes the name allocation for each fact-table key. The drafts apply and format in a scratch copy of c4a93f80b. Their Cargo tests are pending.

The fresh baseline revision and binary hash in this directory match the explorer results recorded above.

## Outcome

The implementation draft landed as part of [PR #2780](https://github.com/bitwisecook/tcl-lsp/pull/2780) with the rest of #2417. Caller facts are keyed by a typed `CallerScope`, and a fresh explorer replay of `top.tcl` matches `top2.tcl`. See [the #2417 design record](../2417/final/design.md).
