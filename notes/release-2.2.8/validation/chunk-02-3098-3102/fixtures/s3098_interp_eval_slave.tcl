package require tcltest
proc Make {} {interp eval {} {set absent 1}}
Make
puts $absent
