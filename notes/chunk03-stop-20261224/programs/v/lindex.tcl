proc f {a c} {set b [lindex $a 0]; if {$c} {puts $b}; return ok}
puts [catch {f "\{" 0} m]$m
puts [f 2 1]
