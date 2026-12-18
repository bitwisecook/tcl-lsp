proc Make {} {upvar #0 absent a; set a 1}
Make
puts [list $absent $absent]
