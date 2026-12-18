package require tcltest
proc Make {n} {upvar 1 $n a; set a 1}
if {1} {Make absent}
puts $absent
