puts [catch {expr {"NaN" || 2}} m]:$m
set x NaN; puts [catch {if {$x} {puts y}} m]:$m
puts [catch {expr {$x+1}} m]:$m
