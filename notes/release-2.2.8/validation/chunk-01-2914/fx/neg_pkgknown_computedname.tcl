package require tcltest
proc Make {args} {uplevel 1 {set absent 1}}
proc run {} {set cmd Make; $cmd new; puts $absent}
run
