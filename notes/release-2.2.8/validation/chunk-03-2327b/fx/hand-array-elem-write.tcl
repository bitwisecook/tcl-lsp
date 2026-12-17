proc p {c} {
  set x(a) [expr {$c*2}]
  if {$c} { catch {set x(a) 77}; puts "x=$x(a)" } else { puts none }
}
p 0; p 1
