rename incr plus
proc p {} {set n 41; set r [catch {plus n} m]; puts $r,$m; puts $n}
p
