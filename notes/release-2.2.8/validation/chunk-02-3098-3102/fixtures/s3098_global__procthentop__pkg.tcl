package require tcltest
proc Make {} {global absent; set absent 1}
proc run {} {Make}
run
puts $absent
