package require tcltest
interp alias {} Make {} set ::absent 1
proc Make {args} {}
Make
puts $absent
