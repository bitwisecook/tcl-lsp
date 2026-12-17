package require tcltest
proc Make {args} {upvar #0 absent a; set a 1}
Make new
puts $absent
