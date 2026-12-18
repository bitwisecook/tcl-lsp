package require tcltest
proc Impl {} {set ::absent 1}
interp alias {} Make {} Impl
rename Make Make2
Make2
puts $absent
