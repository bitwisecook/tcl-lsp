package require tcltest
proc Make {} {global absent; set absent 1}
Make
Make
puts $absent
