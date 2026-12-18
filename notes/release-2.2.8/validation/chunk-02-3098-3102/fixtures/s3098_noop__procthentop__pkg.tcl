package require tcltest
proc Make {} {}
proc run {} {Make}
run
puts $absent
