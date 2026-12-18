package require tcltest
proc Make {} {set absent 1}
catch {Make}
puts $absent
