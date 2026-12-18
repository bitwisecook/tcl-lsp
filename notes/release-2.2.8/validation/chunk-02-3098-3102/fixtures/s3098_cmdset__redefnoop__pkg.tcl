package require tcltest
proc Make {} {set c set; $c ::absent 1}
proc Make {args} {}
Make
puts $absent
