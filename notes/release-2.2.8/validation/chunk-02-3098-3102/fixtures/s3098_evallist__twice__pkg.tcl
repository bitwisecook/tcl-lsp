package require tcltest
proc Make {} {eval [list set ::absent 1]}
Make
Make
puts $absent
