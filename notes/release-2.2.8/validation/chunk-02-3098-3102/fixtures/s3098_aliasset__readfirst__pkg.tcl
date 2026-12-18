package require tcltest
interp alias {} Make {} set ::absent 1
puts $absent
Make
