package require tcltest
proc Impl {} {set ::absent 1}
interp alias {} Make {} Impl
catch {Make}
puts $absent
