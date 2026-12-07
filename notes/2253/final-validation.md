# Validation for #2253

Baseline gate failure: make's parsed prerequisite graph omitted `xtask-dialect-drift`. Direct `make xtask-dialect-drift` detected 14 sites. The extracted make reachability checker failed with that target missing and passed with the prerequisite restored. The candidate direct lint reported zero violations. The initial candidate's full syntax, compiler and LSP core suites passed with 587, 10,503 and 3,714 tests.

The original Jim editor regression failed because the requested Inline Proc action was enabled. Under Jim 0.81 and 0.84, applying that edit leaks the variable named `a b` and changes stdout from `0 0 0` to `1 0 0`. In both C Tcl 8.6.18 and 9.0.5 the original errors out before writing. The transformed program also errors, but its stderr loses the `loop` procedure frame. On the branch rebased to `197a9fb28`, the C Tcl regression failed first because the action was enabled. The refined guard declines that invalid-list edit in the shared refactor. The valid greeting edit remains an oracle control.

The second application of the proposed fix changes only the LSP core and its editor regression. The syntax and compiler implementations are byte-identical to their initial green suite runs. Recent `rust` changes on this branch's fast-forward were in package discovery and VM test files. The final gates cover the new base.
