# C Tcl script and procedure identity

The pinned Tcl 9.0.5 compiler keeps an optional `Proc *` in `CompileEnv` (`generic/tclCompile.h` line 296). A procedure body compile sets `compiledProcPtr` (`generic/tclProc.c` line 1994), compilation consumes it (`generic/tclCompile.c` line 1453), and bytecode retains it (`generic/tclCompile.c` line 2911). The procedure separately holds a `Command *` for namespace context (`generic/tclInt.h` line 1051).

The interpreter creates its root frame in the global namespace with frame flags zero (`generic/tclBasic.c` line 1051). Frame initialisation clears `procPtr` (`generic/tclNamesp.c` line 452). Procedure calls set `FRAME_IS_PROC` and a procedure pointer (`generic/tclProc.c` line 1576). Other scripts can execute in different contexts. Procedure pointer absence alone does not identify the interpreter's root frame.

`frame-identity.tcl` checks `info frame` and `info level`. Pinned C Tcl 8.6.18 and 9.0.5 both report no procedure name at script scope and the real qualified names `::top` and `::stats::top` at procedure scope, with empty stderr and exit status zero.
