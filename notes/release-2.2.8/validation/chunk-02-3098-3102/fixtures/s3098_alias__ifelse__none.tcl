proc Impl {} {set ::absent 1}
interp alias {} Make {} Impl
if {[llength $::argv] > 5} {set absent 0} else {Make}
puts $absent
