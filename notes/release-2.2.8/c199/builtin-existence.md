# C220 Tcl 8.4 W210 on a rebound typed update

Fresh C199 CLI and LSP binaries still report W210 on the following source, at CLI 2:1 and settled LSP 1:0 under Tcl 8.4. The actual invocation reaches the source procedure. Tcl 8.4.20 through 9.1.0 all print `side` and exit 0. The Tcl 9.0 profile is W210-clean in both surfaces.

```tcl
proc incr {args} {puts side; return 0}
incr z
```

With only `incr z`, the Tcl 8.4 profile correctly emits W210 at CLI 1:1 and LSP 0:0, and Tcl 8.4.20 exits 1 with a missing-variable error. Tcl 8.5 through 9.1 create the variable and exit 0. The Tcl 9.0 profile is clear.

Use the [C199 probe commands](README.md) for the two scripts with `--code W210` added to the CLI probe. Run each file directly under the pinned Tcl interpreters for the exit and output checks.

Deferred for the diagnostic pass. The existence diagnostic needs to distinguish the builtin's implicit read of its destination from substitutions in the source arguments, which still run with a rebound head.
