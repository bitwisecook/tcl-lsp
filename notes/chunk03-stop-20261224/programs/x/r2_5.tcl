rename set S; proc set {a b} {return kept}
proc p {c} {S n 41; S m 2; S k 3
set n 5; if {$n == 5} {puts a} else {puts b}; puts $n}
p 1
p 0
puts [p 1]
