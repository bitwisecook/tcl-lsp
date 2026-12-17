proc p {c d} {
  set x [expr {$c*2}]
  if {$c} { if {$d} { catch {set x 9} }; if {$d} { puts "d x=$x" } else { puts "nd x=$x" } } else { puts none }
}
foreach {a d} {0 0 1 0 1 1} {p $a $d}
