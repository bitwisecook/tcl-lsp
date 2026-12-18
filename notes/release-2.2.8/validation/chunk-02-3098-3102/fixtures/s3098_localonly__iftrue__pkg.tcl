package require tcltest
proc Make {} {set absent 1}
if {1} {Make}
puts $absent
