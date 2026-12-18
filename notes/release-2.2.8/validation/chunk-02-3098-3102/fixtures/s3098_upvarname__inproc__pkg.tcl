package require tcltest
proc Make {n} {upvar 1 $n a; set a 1}
proc run {} {Make absent; puts $absent}
run
