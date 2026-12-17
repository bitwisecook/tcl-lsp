package require tcltest
proc Make {args} {return obj}
Make new
if {[info exists x]} {puts hi}
puts $absent
