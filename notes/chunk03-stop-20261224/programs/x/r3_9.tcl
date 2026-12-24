rename set S; proc set {a b} {puts trace; uplevel 1 [list S $a $b]}
proc p {c} {S n 41; S m 2; S k 3
set n [expr {1+2}]; puts $n; incr n; puts $n}
p 1
p 0
puts [p 1]
