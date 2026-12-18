proc Make {} {global absent; set absent 1}
Make
puts [list $absent $absent]
