proc f {n} {set t 0; for {set i 0} {$i < $n} {incr i} {incr t x}; return $t}
puts [catch {puts [f 3]} m]; puts $m
