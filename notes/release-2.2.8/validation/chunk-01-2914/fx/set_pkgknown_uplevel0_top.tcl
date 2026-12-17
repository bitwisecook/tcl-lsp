package require tcltest
proc Make {args} {uplevel #0 {set absent 1}}
Make new
puts $absent
