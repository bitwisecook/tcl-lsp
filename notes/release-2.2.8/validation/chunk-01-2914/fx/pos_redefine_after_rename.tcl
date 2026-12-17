package require tcltest
proc Make {args} {return a}
rename Make Old
proc Make {args} {return b}
proc run {} {Make; puts $absent}
run
