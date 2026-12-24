proc f {i} {array set d {a 1}; set r [expr {$d($i) == $d($i)}]; return $r}
puts [catch {f a} m]:$m
