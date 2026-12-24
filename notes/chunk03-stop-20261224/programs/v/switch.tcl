proc f {a c} {set b [expr {$a+1}]; switch $c {1 {puts $b} default {}}; return ok}
puts [catch {f x 0} m]$m
puts [f 2 1]
