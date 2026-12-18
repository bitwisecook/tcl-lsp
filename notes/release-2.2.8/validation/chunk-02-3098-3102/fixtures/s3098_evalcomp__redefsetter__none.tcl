proc Make {args} {}
Make
proc Make {} {set v absent; eval set ::$v 1}
Make
puts $absent
