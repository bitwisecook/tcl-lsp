package require tcltest
proc Make {n} {upvar 1 $n a; set a 1}
Make absent
Make absent
puts $absent
