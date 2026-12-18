package require tcltest
proc Make {n} {upvar 1 $n a; set a 1}
proc Make {args} {}
Make absent
puts $absent
