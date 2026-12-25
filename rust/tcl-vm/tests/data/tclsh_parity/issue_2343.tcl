# #2343: runtime/rust: "invalid command name" carries `-errorcode NONE` where C Tcl gives `TCL LOOKUP COMMAND name`
catch {nosuch} m o
puts [dict get $o -errorcode]
