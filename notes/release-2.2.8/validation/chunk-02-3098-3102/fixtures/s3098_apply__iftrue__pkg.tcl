package require tcltest
proc Make {} {apply {{} {set ::absent 1}}}
if {1} {Make}
puts $absent
