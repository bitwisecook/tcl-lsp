# Current dialect drift gate reproduction

The xtask built for C75 was run from `0081f82bc` with only the C85 workflow and shell changes in the worktree. The xtask source, compiler, syntax and LSP core match their compiled source. `target/x86_64-unknown-linux-gnu/debug/xtask dialect-drift` exits 1 with 14 sites. The full output is `current-direct.log`.

`make -np xtask-check` does not emit a `cargo xtask dialect-drift` command. The target name is still after the `##` help comment. The six additional matches compared with #2253's original report are three list reads in compiler control flow, a list read in constant substitution, an ambient expression parse in SCCP, and a Tcl 8.4 lexer constructor in the syntax owner. These need to be evaluated against the current owner before enabling the gate. The original eight-line patch remains an off-tree draft.

Luna classified eight reports as document reads and six as release-specific, synthetic, or explicit default-grammar ingress uses. The current draft routes the eight existing reads through the profile, word-rule or expression owner. It adds focused comments at the six sites with existing fixed contracts. No additional read or parse was introduced by this draft. The older candidate needed two context updates. Use `current-test-first.patch` then `current-candidate.patch`.

The reachability regression fails before the wiring change and passes after, and the proposed `make -np` graph emits the dialect-drift command. The source of the current xtask lint, compiled with a temporary root adapter, returns 14 errors on the original affected files and zero on the modified copies. This check is scoped to the affected file copies. Full rust-check, product regressions and interpreter comparisons are pending.
