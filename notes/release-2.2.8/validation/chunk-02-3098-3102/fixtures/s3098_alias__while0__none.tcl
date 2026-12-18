proc Impl {} {set ::absent 1}
interp alias {} Make {} Impl
while {0} {Make}
puts $absent
