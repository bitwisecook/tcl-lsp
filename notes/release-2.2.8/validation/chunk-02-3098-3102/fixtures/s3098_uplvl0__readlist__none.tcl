proc Make {} {uplevel #0 {set absent 1}}
Make
puts [list $absent $absent]
