rename set S; proc set {a b} {return kept}
proc p {c} {S n 41; S m 2; S k 3
set n 5; set k [list $n]; puts $k}
p 1
p 0
puts [p 1]
