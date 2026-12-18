proc Make {args} {}
Make
proc Make {} {eval [list set ::absent 1]}
Make
puts $absent
