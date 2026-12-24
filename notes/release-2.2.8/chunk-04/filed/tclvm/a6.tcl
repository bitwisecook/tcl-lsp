proc f {i} {array set d {a 1}; if {$d($i) == 1} {return y}; return n}
puts [catch {f a} m]:$m
