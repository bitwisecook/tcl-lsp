package require tcltest
foreach i {1} {proc Make {args} {return obj}}
proc run {} {Make new; puts $absent}
run
