package require tcltest
proc Make {args} {return obj}
foreach i {1 2} {Make new}
puts $absent
