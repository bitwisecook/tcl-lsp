proc f {n} {set t 0; for {set i 0} {$i < $n} {incr i} {set t [expr {$t / ($i - 2)}]}; return $t}
puts [catch {puts [f 4]} m]; puts $m
