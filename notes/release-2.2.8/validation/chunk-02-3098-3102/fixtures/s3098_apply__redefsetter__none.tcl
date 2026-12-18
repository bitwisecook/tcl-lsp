proc Make {args} {}
Make
proc Make {} {apply {{} {set ::absent 1}}}
Make
puts $absent
