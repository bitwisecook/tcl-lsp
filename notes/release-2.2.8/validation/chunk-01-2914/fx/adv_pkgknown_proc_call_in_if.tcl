package require tcltest
proc Make {args} {return obj}
if {1} {Make new}
puts $absent
