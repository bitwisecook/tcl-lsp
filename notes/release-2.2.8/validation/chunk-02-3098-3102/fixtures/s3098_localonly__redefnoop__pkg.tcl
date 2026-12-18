package require tcltest
proc Make {} {set absent 1}
proc Make {args} {}
Make
puts $absent
