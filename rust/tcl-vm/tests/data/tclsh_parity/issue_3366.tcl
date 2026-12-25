# #3366: TclVM: lrepeat 0 returns an empty list under Tcl 8.5, where tclsh raises
puts [catch {lrepeat 0 a} m]:$m
