package require tcltest
proc Make {} {set absent 1}
proc run {} {Make; puts $absent}
run
