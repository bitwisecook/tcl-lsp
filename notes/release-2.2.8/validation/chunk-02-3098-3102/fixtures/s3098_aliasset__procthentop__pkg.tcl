package require tcltest
interp alias {} Make {} set ::absent 1
proc run {} {Make}
run
puts $absent
