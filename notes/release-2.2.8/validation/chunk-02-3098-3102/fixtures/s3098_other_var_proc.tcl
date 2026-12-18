package require tcltest
proc Make {} {uplevel 1 {set other 1}}
proc run {} {Make; puts $absent}
run
