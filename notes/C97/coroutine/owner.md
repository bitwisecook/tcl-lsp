# TclVM script filename ownership

The interpreter owns the actual Tcl filename value. The main file and source entry can each save and restore a previous value at the shared file evaluation boundary, while ordinary coroutine flow swaps leave the value in the interpreter. Cloning an existing TclVM value retains its list or byte representation and the isolated-surrogate spelling. The entry path constructs a value once per file. The getter only clones its shared reference. Error frames continue using the path passed into file evaluation.

All five pinned C Tcl releases confirm separate parent and child interpreter values and the actual file in errorInfo after an override. Tcl 8.6, 9.0 and 9.1 also share the current value across an ordinary coroutine yield and resume. The staged CLI guards cover these, direct file and stdin, setters, surplus arguments, and nested source success and error. The direct host guard checks restoration on one VM in both top-level and sourced mode. The three patches apply together. Red and green Cargo tests are pending.

C103 separately records the existing inability to suspend from within a sourced file. The per-activation saved-value design agrees with the C Tcl order when multiple sourced coroutines later become resumable.
