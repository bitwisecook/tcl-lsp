package require tcltest
proc Make {} {}
foreach i {1 2} {Make}
puts $absent
