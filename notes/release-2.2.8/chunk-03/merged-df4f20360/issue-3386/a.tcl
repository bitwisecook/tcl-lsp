proc f {a c} {set b [expr {1/$a}]; if {$c} {puts $b}; return ok}
puts [catch {f 0 0} m]$m
