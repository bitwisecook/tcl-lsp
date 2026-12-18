package require tcltest
interp alias {} Make {} set ::absent 1
foreach i {1 2} {Make}
puts $absent
