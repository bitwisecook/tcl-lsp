package require tcltest
proc Make {} {eval {set ::absent 1}}
catch {Make}
puts $absent
