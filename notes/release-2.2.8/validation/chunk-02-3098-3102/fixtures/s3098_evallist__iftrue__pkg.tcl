package require tcltest
proc Make {} {eval [list set ::absent 1]}
if {1} {Make}
puts $absent
