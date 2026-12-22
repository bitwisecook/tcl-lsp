rename incr plus
proc p {} {set n 0; while {[plus n] < 5} {}; puts $n}
p
