proc Make {args} {}
Make
proc Make {} {eval "set ::absent 1"}
Make
puts $absent
