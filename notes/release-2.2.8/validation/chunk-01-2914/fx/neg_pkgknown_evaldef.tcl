package require tcltest
set def {proc Make {args} {uplevel 1 {set absent 1}}}
eval $def
proc run {} {Make new; puts $absent}
run
