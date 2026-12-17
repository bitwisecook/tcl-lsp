package require tcltest
proc Make {args} {set ::absent 1}
Make new
puts $absent
