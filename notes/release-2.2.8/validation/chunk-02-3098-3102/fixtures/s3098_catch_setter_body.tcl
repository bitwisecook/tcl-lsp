package require tcltest
proc Make {} {catch {uplevel 1 {set absent 1}}}
Make
puts $absent
