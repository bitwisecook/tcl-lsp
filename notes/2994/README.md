# #2994 TclOO receiver resolution

## C240 path-only receiver

In the [fixture](repros/path-only-tcloo-receiver.tcl), `namespace path ::shim` makes `obj alpha` reach the object created as `::shim::obj`. There is no global `::obj`. Tcl 8.6.16, 8.6.18, 9.0.4, 9.0.5, 9.1b0 and 9.1.0 each return `hit` from the script. Both calls complete. Tcl 8.4.20 and 8.5.19 report the unavailable TclOO command. To observe the result, run `puts [source path/to/path-only-tcloo-receiver.tcl]` in the pinned Tcl interpreter.

Fresh `49ad99f01` CLI and settled LSP agree on W123 at CLI 7:5 and LSP 6:4 on Tcl 8.6, 9.0 and 9.1. The qualified call stays clear. Both method positions still show `::K::alpha` and offer `alpha` in completion. The corresponding Tk attribute-table fixture on the Tcl 9.1 profile is clear at both calls. This case belongs to #2994's shared receiver facts. The target branch baseline is pending.

Run `python3 .claude/skills/tcl-probe/tcl_probe.py diag FILE --dialect tcl9.1 --tcl-bin /path/to/tcl --require-fresh --show-suppressed` and repeat on the Tcl 8.6 and 9.0 profiles. Open the file in an isolated LSP workspace and wait for settled diagnostics. Hover and completion at zero-based 6:9 and 7:17 show the same method. [Existing receiver issue](https://github.com/bitwisecook/tcl-lsp/issues/2994)

Fresh `5a484aeb8` products confirm the same W123 and the same two hover and completion results on all three profiles. The next baseline covers the original constructor receiver, literal `foreach` class names, the class-object name collision, inherited and cross-file `prepareRename`, the workspace shadow and the path-only receiver. Eight Tcl pins pass all 80 native reference comparisons with the expected TclOO release floor.
