package require tcltest
proc Make {} {apply {{} {set ::absent 1}}}
proc run {} {Make; puts $absent}
run
