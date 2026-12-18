package require tcltest
proc Make {} {}
catch {Make}
puts $absent
