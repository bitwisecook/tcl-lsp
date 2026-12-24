proc f {i} {array set d {a 1}; return [expr {$d($i)+1}]}
puts [catch {f a} m]:$m
