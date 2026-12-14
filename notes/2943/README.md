# #2943 load-time call order

`rust` already carries `ca43e8791`, which moved `interp` existence checks to `interprocedural::eager::EagerInvocations`. The executable compiler and server sources have no remaining references to the earlier `CallGraph`. The existing [#2289 regressions](../2289/group12/README.md) cover the uncalled creator and a creator called before the read.

The [original witness set](../2289/group12/witness) includes direct and transitive calls, calls after the interpreter read, caught misses, and `interp create` inside a command substitution. All 72 reference runs of these nine cases agree on Tcl 8.4.20, 8.5.19, 8.6.16, 8.6.18, 9.0.4, 9.0.5, 9.1b0 and 9.1.0. The dedicated issue worktree tracks `fb95256f8`. Its fresh CLI, settled LSP and compiler regression checks are running.
