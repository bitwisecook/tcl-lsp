proc p {a} {set y $a; return foo}
proc q {} {set y 1; set z $y; return bar}
proc r {a} {incr a; return [expr {$a * 2}]}
proc s {} {append t x; append t y; return $t}
puts [p 1][q][r 4][s]
