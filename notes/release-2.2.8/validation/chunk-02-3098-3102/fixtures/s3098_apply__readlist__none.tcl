proc Make {} {apply {{} {set ::absent 1}}}
Make
puts [list $absent $absent]
