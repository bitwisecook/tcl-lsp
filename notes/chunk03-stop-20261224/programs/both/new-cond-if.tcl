rename incr plus
proc p {} {set n 41; if {[plus n] > 0} {puts yes}; puts $n}
p
