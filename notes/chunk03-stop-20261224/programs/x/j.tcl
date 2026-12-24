rename set S; rename append set
S n 4
set n 5
puts $n
if {$n == 5} {puts five} else {puts [string length $n]}
