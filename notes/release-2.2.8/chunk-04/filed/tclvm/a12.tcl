proc f {i} {set d(a) 1; while {$d($i) < 3} {incr d($i)}; return $d($i)}
puts [catch {f a} m]:$m
