package require tcltest
proc Make {} {eval {set ::absent 1}}
foreach i {1 2} {Make}
puts $absent
