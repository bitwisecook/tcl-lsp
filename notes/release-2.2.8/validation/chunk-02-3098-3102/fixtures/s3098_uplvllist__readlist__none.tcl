proc Make {} {uplevel 1 [list set absent 1]}
Make
puts [list $absent $absent]
