proc Make {args} {}
Make
proc Make {} {apply {{} {uplevel 2 {set absent 1}}}}
Make
puts $absent
