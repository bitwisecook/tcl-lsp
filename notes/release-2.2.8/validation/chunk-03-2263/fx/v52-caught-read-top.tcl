set x 1
puts [unset x]
puts [catch {puts $x} m]
puts $m
