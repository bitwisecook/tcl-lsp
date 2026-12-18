package require tcltest
proc Make {} {set c set; $c ::absent 1}
Make
Make
puts $absent
