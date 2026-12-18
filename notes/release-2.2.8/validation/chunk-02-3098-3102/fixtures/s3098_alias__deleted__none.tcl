proc Impl {} {set ::absent 1}
interp alias {} Make {} Impl
rename Make {}
catch {Make}
puts $absent
