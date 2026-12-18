package require tcltest
proc Make {} {}
if {[llength $::argv] > 5} {Make}
puts $absent
