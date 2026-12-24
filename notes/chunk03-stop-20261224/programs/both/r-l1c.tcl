proc p {x} {set n 1; switch -regexp -- $x {1 {puts $n; set m [string length [append n 2]]}}}
p 0
p 1
