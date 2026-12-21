# Independent legacy Tcl cancellation option-list control

Both native Tcl 8.4.20 and 8.5.19 refuse `interp cancel` while including `aliases` in the valid options. The caught status is 1 on both pins. Tcl 8.4.20 reports `NONE`; Tcl 8.5.19 reports `TCL LOOKUP INDEX option cancel`. This confirms the native option list for the C258 integration comparison after #3214 exposed the TclVM `interp aliases` command. [Fixture](legacy-option-list.tcl) · [Pinned results](legacy-option-list.log)
