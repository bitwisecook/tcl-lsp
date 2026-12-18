proc Make {} {apply {{} {uplevel 2 {set absent 1}}}}
Make
puts [list $absent $absent]
