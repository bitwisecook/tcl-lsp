proc bump {} { upvar 1 x v; incr v 100 }
proc p {c} {
  set x [expr {$c*2}]
  if {$c} { bump; puts "x=$x" } else { puts none }
}
p 0; p 1
