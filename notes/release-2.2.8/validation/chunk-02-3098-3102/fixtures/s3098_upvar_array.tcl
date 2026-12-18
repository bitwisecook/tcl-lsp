package require tcltest
proc Make {} {upvar 1 absent a; set a(k) 1}
Make
puts $absent(k)
