package require tcltest
proc Make {} {global absent; set absent 1}
puts $absent
Make
