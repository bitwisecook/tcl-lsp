# #2947 body labels and execution namespaces

The [collision control](repros/body-label-collision.tcl) defines a procedure named `::apply#0` and also includes a global lambda with the same synthetic label. The [renamed control](repros/body-label-control.tcl) changes only the procedure's name and call. An explicit lambda namespace switches `q` to the worker command on releases with `apply`. Tcl 8.4 runs that branch through `namespace eval`.

Run `tclsh8.6 repros/body-label-collision.tcl` from this directory and repeat for the renamed control. On Tcl 8.4.20, 8.5.19, 8.6.16, 8.6.18, 9.0.4, 9.0.5, 9.1b0 and 9.1.0, both scripts print `global` then `worker`, exit 0 and have empty stderr. The 16 native results establish the controls. Fresh product verification is pending.

Current `rust` stores an execution namespace on the IR procedure used for a synthetic body. Its registration still derives that namespace from the synthetic key. The eager invocation walk uses `::top` for top-level and method calls and passes synthetic keys as callers. `Defined::of` can still look up a procedure's name in the synthetic body map. C119 covers that identity overlap. C120 covers the execution namespace and still needs a product witness for a non-global top-level build.
