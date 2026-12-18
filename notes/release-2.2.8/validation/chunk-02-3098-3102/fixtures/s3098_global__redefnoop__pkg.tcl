package require tcltest
proc Make {} {global absent; set absent 1}
proc Make {args} {}
Make
puts $absent
