proc f {a c} {set b [expr {$a+1}]; if {$c} {puts $b}; return ok}
puts [catch {f x 0} m]$m
puts [f 2 1]
