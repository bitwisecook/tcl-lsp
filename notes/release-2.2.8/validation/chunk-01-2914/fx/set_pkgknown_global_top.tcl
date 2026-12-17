package require tcltest
proc Make {args} {global absent; set absent 1}
Make new
puts $absent
