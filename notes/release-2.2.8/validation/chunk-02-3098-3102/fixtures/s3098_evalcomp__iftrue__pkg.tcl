package require tcltest
proc Make {} {set v absent; eval set ::$v 1}
if {1} {Make}
puts $absent
