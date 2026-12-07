# Current dialect drift gate reproduction

The xtask built for C75 was run from `0081f82bc` with only the C85 workflow and shell changes in the worktree. The xtask source, compiler, syntax and LSP core match their compiled source. `target/x86_64-unknown-linux-gnu/debug/xtask dialect-drift` exits 1 with 14 sites. The full output is `current-direct.log`.

`make -np xtask-check` does not emit a `cargo xtask dialect-drift` command. The target name is still after the `##` help comment. The six additional matches compared with #2253's original report are three list reads in compiler control flow, a list read in constant substitution, an ambient expression parse in SCCP, and a Tcl 8.4 lexer constructor in the syntax owner. These need to be evaluated against the current owner before enabling the gate. The original eight-line patch remains an off-tree draft.
