package require tcltest
proc Make {} {eval {set ::absent 1}}
puts $absent
Make
