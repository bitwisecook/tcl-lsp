package require tcltest
proc Make {args} {return obj}
set q [Make new]
puts $absent
