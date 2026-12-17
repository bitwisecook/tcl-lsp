set d [file dirname [info script]]
catch {source [file join $d none_such.tcl]}
proc Make {args} {return obj}
set q [Make new]
puts $absent
