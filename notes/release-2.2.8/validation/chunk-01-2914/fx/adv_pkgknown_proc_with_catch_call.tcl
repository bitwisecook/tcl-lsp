package require tcltest
proc Make {args} {return obj}
catch {Make new}
puts $absent
