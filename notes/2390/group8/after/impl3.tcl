proc d {n} { expr {$nope * 2} }
puts [catch {puts [d 4]} m]; puts $m
