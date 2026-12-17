set x 0
proc p {c} {
  global x
  set x [expr {$c*2}]
  if {$c} { catch {set x 77}; puts "x=$x" } else { puts none }
}
p 0; p 1; puts $x
