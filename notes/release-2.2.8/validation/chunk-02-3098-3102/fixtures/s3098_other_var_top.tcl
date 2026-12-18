package require tcltest
proc Make {} {uplevel 1 {set other 1}}
Make
puts $absent
