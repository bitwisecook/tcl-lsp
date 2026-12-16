set g 7
proc p {} { global g; puts [unset g]; puts [info exists g] }
p
puts [catch {set g} m]
puts $m
