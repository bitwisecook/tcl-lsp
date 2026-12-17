package require tcltest
proc Make {args} {uplevel #0 {set absent 1}}
set cmd Make
$cmd new
puts $absent
