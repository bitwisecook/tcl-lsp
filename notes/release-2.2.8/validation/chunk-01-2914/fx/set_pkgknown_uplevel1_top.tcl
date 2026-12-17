package require tcltest
proc Make {args} {uplevel 1 {set absent 1}}
Make new
puts $absent
