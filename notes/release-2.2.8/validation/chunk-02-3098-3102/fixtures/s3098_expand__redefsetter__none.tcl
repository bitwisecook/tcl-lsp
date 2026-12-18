proc Make {args} {}
Make
proc Make {} {set cmd {set ::absent 1}; {*}$cmd}
Make
puts $absent
