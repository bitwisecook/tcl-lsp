proc p {} {set n 5; catch {expr {$n + 1}} n; puts $n}
puts [catch p r]$r
