catch {Make}
proc Impl {} {set ::absent 1}
interp alias {} Make {} Impl
puts $absent
