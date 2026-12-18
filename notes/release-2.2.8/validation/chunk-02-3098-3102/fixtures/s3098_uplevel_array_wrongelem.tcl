package require tcltest
proc Make {} {uplevel 1 {set absent(k) 1}}
Make
puts $absent(z)
