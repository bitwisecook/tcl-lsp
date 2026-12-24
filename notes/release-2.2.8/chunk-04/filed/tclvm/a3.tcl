proc f {i} {array set d {a 1}; puts [expr {$d($i)}]}
puts [catch {f a} m]:$m
