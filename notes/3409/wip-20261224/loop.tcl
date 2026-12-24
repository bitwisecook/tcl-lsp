proc p {} {for {set i 0} {$i < [string length [concat abc {}]]} {incr i} {}; return $i}
puts [p]
proc q {} {set s {}; foreach x {a b} {set s [concat $s {}]; append s $x}; return <$s>}
puts [q]
proc r {} {set n 0; foreach x {a b} {set v [concat $x {}]; incr n [string length $v]}; return $n}
puts [r]
proc w {} {set i 0; while {$i < 3} {incr i}; return $i}
puts [w]
