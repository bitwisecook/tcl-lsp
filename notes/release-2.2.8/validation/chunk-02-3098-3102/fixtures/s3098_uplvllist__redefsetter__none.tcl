proc Make {args} {}
Make
proc Make {} {uplevel 1 [list set absent 1]}
Make
puts $absent
