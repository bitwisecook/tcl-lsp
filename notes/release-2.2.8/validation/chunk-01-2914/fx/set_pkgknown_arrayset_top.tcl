package require tcltest
proc Make {args} {global absent; array set absent {a 1}}
Make new
puts $absent(a)
