proc p {c} {
  set x [expr {$c*2}]
  if {$c} { puts "x=$x"; catch {set x 9}; puts "x=$x" } else { puts none }
}
p 0; p 1
