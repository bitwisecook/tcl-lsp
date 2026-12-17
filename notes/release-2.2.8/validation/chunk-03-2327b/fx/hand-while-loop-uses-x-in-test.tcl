proc p {c} {
  set x [expr {$c*2}]
  if {$c} { set n 0; while {$x < 8} { incr n; incr x 3 }; puts "x=$x n=$n" } else { puts none }
}
p 0; p 1
