package require tcltest
proc Make {} {apply {{} {uplevel 2 {set absent 1}}}}
if {1} {Make}
puts $absent
