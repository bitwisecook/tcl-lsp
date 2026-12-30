# #3000: a string read of a computed integer keeps its value.
set m [expr {-9223372036854775807 - 1}]
set n $m
string length $m
puts [catch {format "%d %x" $m $m} r]:$r
puts [expr {$m == -8}]
