proc Make {args} {}
Make
proc Make {} {uplevel 1 {set absent 1}}
Make
puts $absent
