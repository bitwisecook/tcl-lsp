package require tcltest
proc Make {} {eval "set ::absent 1"}
if {1} {Make}
puts $absent
