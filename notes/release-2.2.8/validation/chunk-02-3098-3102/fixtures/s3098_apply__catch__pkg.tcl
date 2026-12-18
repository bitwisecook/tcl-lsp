package require tcltest
proc Make {} {apply {{} {set ::absent 1}}}
catch {Make}
puts $absent
