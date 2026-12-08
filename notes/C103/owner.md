# TclVM coroutine suspension inside source

Run the fixtures from this directory with Tclsh or TclVM reading them from stdin, so every product sees the same relative source pathname. Pinned Tcl 8.6.18, 9.0.5 and 9.1.0 agree on stdout for both scripts and exit with empty stderr. The TclVM 9.0 executable built during the C88 validation instead reports `cannot yield: C stack busy`. Its SHA256 is `6328cf697cddbe6b502245793b74db2c72b8017adc9eba42d6bc0685bfc5587b`.

C Tcl lets the caller see the source's current filename when the coroutine yields. The coroutine sees the caller's override on resume. On return or error, a sourced script restores the value saved when it entered. Two sourced coroutines can resume out of order and restore their own saved values individually.

TclVM evaluates source synchronously through `eval_file_with_input` and a plain activation. The coroutine command rejects yielding across that nested activation depth. The continuation and its cleanup are separate from the C97 filename ownership change. Reuse the VM's existing resumable activation design. Exercise deletion and error cleanup before changing source scheduling. The separate package-loader suspension path from #2200 has its own verified cases.
