package require tcltest
proc Make {} {set c set; $c ::absent 1}
if {1} {Make}
puts $absent
