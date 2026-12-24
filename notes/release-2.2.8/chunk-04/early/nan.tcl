set x NaN; if {[catch {if {$x * 1 || 1} {puts y}} m]} {puts $m}
puts [catch {expr {"NaN" || 2}} m]$m
