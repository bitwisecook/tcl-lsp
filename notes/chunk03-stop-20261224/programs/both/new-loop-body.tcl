rename incr plus
proc p {} {set n 0; for {set i 0} {$i < 3} {incr2 i} {puts [plus n]}; puts $n}
interp alias {} incr2 {} plus
p
