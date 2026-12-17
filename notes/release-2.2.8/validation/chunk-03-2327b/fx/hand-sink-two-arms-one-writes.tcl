proc p {c} {
  set x [expr {$c*2}]
  if {$c == 1} { foreach q 1 {set x 50}; puts "a$x" } elseif {$c == 2} { puts "b$x" } else { puts none }
}
foreach a {0 1 2} {p $a}
