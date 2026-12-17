set d [file dirname [info script]]
catch {source [file join $d none_such.tcl]}
proc Impl {args} {return obj}
interp alias {} Make {} Impl
set q [Make new]
puts $absent
