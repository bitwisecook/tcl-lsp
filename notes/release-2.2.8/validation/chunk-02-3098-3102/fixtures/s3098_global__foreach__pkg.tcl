package require tcltest
proc Make {} {global absent; set absent 1}
foreach i {1 2} {Make}
puts $absent
