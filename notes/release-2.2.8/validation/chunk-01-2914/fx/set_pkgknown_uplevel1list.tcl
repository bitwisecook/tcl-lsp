package require tcltest
proc Make {args} {uplevel 1 [list set absent 1]}
proc run {} {Make new; puts $absent}
run
