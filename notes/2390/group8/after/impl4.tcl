proc d {n} { expr {$n / 0}; return 1 }
puts [catch {puts [d 4]} m]; puts $m
