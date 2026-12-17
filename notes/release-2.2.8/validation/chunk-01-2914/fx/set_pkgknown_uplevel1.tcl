package require tcltest
proc Make {args} {uplevel 1 {set absent 1}}
proc run {} {Make new; puts $absent}
run
