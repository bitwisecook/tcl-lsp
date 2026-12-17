proc p {c} {
  set x [expr {$c*2}]
  set y [expr {$c*3}]
  if {$c} { catch {set y 5}; puts "x=$x y=$y" } else { puts none }
}
p 0; p 1
