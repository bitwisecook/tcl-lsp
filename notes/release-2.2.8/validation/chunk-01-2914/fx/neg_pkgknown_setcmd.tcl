package require tcltest
proc Make {args} {uplevel 1 {set absent 1}}
set cmd Make
proc run {} {global cmd; [set cmd] new; puts $absent}
run
