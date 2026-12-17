package require tcltest
proc Make {args} {return obj}
proc run {} {Make new; puts $absent}
run
set cmd Make
$cmd new
