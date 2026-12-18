package require tcltest
proc Make {} {uplevel 1 {set absent 1}}
proc run {} {Make}
run
puts $absent
