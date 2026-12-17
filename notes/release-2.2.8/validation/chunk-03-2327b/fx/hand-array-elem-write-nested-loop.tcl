proc p {c} {
  set x(a) [expr {$c*2}]
  if {$c} { foreach q 1 {incr x(a) 5}; puts "x=$x(a)" } else { puts none }
}
p 0; p 1
