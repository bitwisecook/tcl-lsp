proc p {c} {
  set x [expr {$c*2}]
  if {$c == 0} { puts zero } elseif {[catch {incr x}] == 0 && $c == 1} { puts "one x=$x" } elseif {$c == 2} { puts "two x=$x" } else { puts "other x=$x" }
}
foreach a {0 1 2 3} {p $a}
