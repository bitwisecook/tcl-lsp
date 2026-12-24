rename set S; interp alias {} set {} append
proc p {c} {S n 41; S m 2; S k 3
set n x; switch $n {x {puts x} default {puts d}}}
p 1
p 0
puts [p 1]
