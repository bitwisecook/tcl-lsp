proc p {c} {
  set x [expr {$c*2}]
  trace add variable x read {apply {{n1 n2 op} {upvar 1 $n1 v; set v 1000}}}
  if {$c} { puts "x=$x" } else { puts none }
}
p 0; p 1
