package require tcltest
proc Make {args} {return obj}
Make new
puts $absent
set c Make
$c new
