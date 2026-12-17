package require tcltest
proc Make {args} {return a}
proc Make {args} {return b}
proc run {} {Make new; puts $absent}
run
