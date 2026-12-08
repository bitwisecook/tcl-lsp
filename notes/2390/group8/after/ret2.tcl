proc p {a} {return [expr {$a * 2}]}
puts [catch {puts [p x]} m]; puts $m
puts [p 4]
