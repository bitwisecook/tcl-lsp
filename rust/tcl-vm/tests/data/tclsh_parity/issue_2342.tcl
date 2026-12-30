# #2342: tclvm: variable errors carry no C Tcl `-errorcode` (`NONE` where C Tcl says `TCL LOOKUP VARNAME`, `TCL READ VARNAME`, `TCL WRITE VARNAME`)
catch {set nosuch} m o
puts [dict get $o -errorcode]
