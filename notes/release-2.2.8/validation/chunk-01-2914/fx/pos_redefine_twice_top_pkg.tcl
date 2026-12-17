package require tcltest
proc Make {args} {return a}
proc Make {args} {return b}
Make new
puts $absent
