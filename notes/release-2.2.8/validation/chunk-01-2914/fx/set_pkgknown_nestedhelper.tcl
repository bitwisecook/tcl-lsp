package require tcltest
proc Set {} {uplevel 2 {set absent 1}}
proc Make {args} {Set}
proc run {} {Make new; puts $absent}
run
