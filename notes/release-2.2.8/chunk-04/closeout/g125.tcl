### d8a
proc f {a c} {set b [expr {1/$a}]; if {$c} {puts $b}; return ok}
puts [catch {f 0 0} m]$m
### d8c
proc f {c} {set b $nope; if {$c} {puts $b}; return ok}
puts [catch {f 0} m]$m
### d8d
proc f {a c} {set b [expr {$a+1}]; if {$c} {puts $b}; return ok}
puts [catch {f x 0} m]$m
### d8e
proc f {a c} {set b [lindex $a 0]; if {$c} {puts $b}; return ok}
puts [catch {f "\{" 0} m]$m
