proc p {a} {return [expr {$a / 0}]}
puts [catch {puts [p 5]} m]; puts $m
