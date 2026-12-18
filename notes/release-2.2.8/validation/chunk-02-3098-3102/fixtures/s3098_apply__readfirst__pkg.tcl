package require tcltest
proc Make {} {apply {{} {set ::absent 1}}}
puts $absent
Make
