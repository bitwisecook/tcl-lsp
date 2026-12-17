proc bump {} { set x 100; return $x }
proc p {c} {
  set x [expr {$c*2}]
  if {$c} { bump; puts "x=$x" } else { puts none }
}
p 0; p 1
