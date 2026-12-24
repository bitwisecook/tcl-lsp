proc f {i} {set d(a) 1; puts [expr {$d($i)*2}]}
puts [catch {f a} m]:$m
