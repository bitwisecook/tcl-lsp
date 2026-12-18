package require tcltest
proc Make {} {}
proc run {} {Make; puts $absent}
run
