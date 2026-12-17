proc Make {args} {return obj}
proc run {} {package require tcltest; Make new; puts $absent}
run
