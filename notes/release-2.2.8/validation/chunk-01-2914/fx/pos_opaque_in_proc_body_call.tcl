package require tcltest
proc Make {args} {return obj}
proc Helper {} {Make new}
proc run {} {Helper; puts $absent}
run
