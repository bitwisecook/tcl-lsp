array set d {a 1}; set i a
puts [catch {puts [expr {$d($i)}]} e]:$e
puts "[expr {$d($i)}]"
