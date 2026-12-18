proc Make {} {eval [list set ::absent 1]}
Make
puts [list $absent $absent]
