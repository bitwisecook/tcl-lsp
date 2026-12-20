# Array defaults through element aliases

The reviewed command `upvar #0 a(k) x; array default set x fallback`
succeeds on all four pinned Tcl 9 builds. Tcl 9.0.4, 9.0.5, 9.1b0 and
9.1.0 return the empty setter result and expose the new default through
`x`. A defined scalar element still returns `TCL WRITE ARRAY`. TclVM
at `40eac01c0` matches both results and exit statuses in file and stdin
mode. Rejecting the alias solely because it names an element would
contradict these reference results. [Review discussion](https://github.com/bitwisecook/tcl-lsp/pull/3218#discussion_r4993137296)

The extended checks found other differences. Native Tcl includes the
promoted cell in the parent array’s size and then rejects a scalar
write to that cell with `TCL WRITE VARNAME`. TclVM reports a parent
size of zero and accepts that write. Standalone rejects the original
promotion with error code `NONE`. The new raw results preserve these
storage cases for #2545 and the variable-cell owner. [Fixture](element-default-alias.tcl) · [Exact replay](replay.json)
