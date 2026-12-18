proc Make {} {uplevel 1 {set absent 1}}
proc Make {} {}
Make
puts $absent
