puts [catch {if {"08"} {puts y} else {puts n}} m]:$m
puts [catch {if {"0o9"} {puts y}} m]:$m
puts [catch {expr {!"08"}} m]:$m
set x 09; puts [catch {if {$x} {puts y}} m]:$m
puts [catch {expr {$x || 0}} m]:$m
puts [catch {expr {$x && 0}} m]:$m
proc p {x} {while {$x} {puts w; break}}; puts [catch {p 08} m]:$m
