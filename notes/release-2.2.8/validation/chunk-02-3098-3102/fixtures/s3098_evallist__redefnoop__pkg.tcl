package require tcltest
proc Make {} {eval [list set ::absent 1]}
proc Make {args} {}
Make
puts $absent
